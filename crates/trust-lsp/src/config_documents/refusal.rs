//! The runtime's refusal of an open configuration document as a diagnostic: the runtime's message,
//! on the place in the document that the refusal names (specification 14 §6.6.12; specification 25
//! §12.3). TOML's reading names its place by the bytes of the text; a refusal of a setting's value
//! names the setting in its message, as the hover names it, and the place is the setting where the
//! document gives it.

use std::ops::Range;

use serde_json::Value;
use tower_lsp::lsp_types::{
    Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range as LspRange,
};
use trust_runtime::config::ConfigRefusal;

use super::describe;
use super::key_path::{self, Entries};
use crate::document_text::LineIndex;

/// The diagnostic of the runtime's refusal `refusal` of `text`, a document whose settings `schema`
/// describes and whose refusals `trust-runtime check` reports with the code `code`.
pub(super) fn diagnostic(
    text: &str,
    schema: &Value,
    code: &str,
    refusal: &ConfigRefusal,
) -> Diagnostic {
    let place = place(text, schema, refusal);
    let lines = LineIndex::new(text);
    let position = |offset: usize| {
        let (line, character) = lines.offset_to_line_col(offset);
        Position::new(line, character)
    };
    Diagnostic {
        range: LspRange::new(position(place.start), position(place.end)),
        severity: Some(DiagnosticSeverity::ERROR),
        code: Some(NumberOrString::String(code.to_owned())),
        source: Some("truST".to_owned()),
        message: refusal.message.clone(),
        ..Diagnostic::default()
    }
}

/// The bytes of `text` that `refusal` names: those of TOML's reading; else the setting that the
/// message names, or the nearest section around it; else the key whose text the message quotes;
/// else the text in a list that the message quotes; else the document's first line.
fn place(text: &str, schema: &Value, refusal: &ConfigRefusal) -> Range<usize> {
    if let Some(span) = &refusal.span {
        return span.clone();
    }
    let (_, entries) = key_path::read(text, usize::MAX);
    let quoted = quoted_texts(&refusal.message);
    let lists = Lists::new(text.len(), &entries);
    let named = setting_named(&refusal.message, schema, &entries);
    named
        .and_then(|name| lists.place_of(&name, &entries, &quoted))
        .or_else(|| key_of_quoted_text(&entries, &quoted))
        .or_else(|| element_of_quoted_text(&entries, &quoted))
        .unwrap_or_else(|| 0..text.find('\n').unwrap_or(text.len()))
}

/// The message of `refusal` with the setting of `text` before it that TOML's reading only points at:
/// `resource.cycle_interval_ms: invalid type: string "fast", expected u64`.
pub(super) fn named(text: &str, refusal: &ConfigRefusal) -> String {
    let message = refusal.message.as_str();
    let Some(value) = &refusal.span else {
        return message.to_owned();
    };
    let (_, entries) = key_path::read(text, usize::MAX);
    let own = entries.keys.iter().find(|(_, key)| {
        text.get(key.end..value.start)
            .is_some_and(|between| between.trim() == "=")
    });
    own.map_or_else(
        || message.to_owned(),
        |(names, key)| {
            let lists = Lists::new(text.len(), &entries);
            format!("{}: {message}", lists.numbered(names, key.start))
        },
    )
}

/// A setting's name as a message writes it, `io.drivers[1].name`: each of its names, with the
/// place of the list's entry that it gives, counted from 0, as the runtime counts them.
#[derive(Debug, PartialEq, Eq)]
struct Name {
    parts: Vec<(String, Option<usize>)>,
    /// Whether the message writes it with dots, rather than as a single name.
    dotted: bool,
}

impl Name {
    /// The names without the places of the entries.
    fn path(&self) -> Vec<String> {
        self.parts.iter().map(|(name, _)| name.clone()).collect()
    }
}

/// The setting that `message` names: its first dotted name that `schema` describes, else its first
/// single name that is the last name of a key of the document, else of a heading.
fn setting_named(message: &str, schema: &Value, entries: &Entries) -> Option<Name> {
    let mut words: Vec<Name> = message
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '[' | ']')))
        .filter_map(name_of_word)
        .collect();
    let keys: Vec<&Vec<String>> = entries.keys.iter().map(|(path, _)| path).collect();
    let headings: Vec<&Vec<String>> = entries
        .headings
        .iter()
        .map(|heading| &heading.path)
        .collect();
    let ends_one_of = |name: &Name, paths: &[&Vec<String>]| {
        !name.dotted
            && paths
                .iter()
                .any(|path| path.last() == Some(&name.parts[0].0))
    };
    let index = words
        .iter()
        .position(|name| name.dotted && describe::full_name(schema, &name.path()).is_some())
        .or_else(|| words.iter().position(|name| ends_one_of(name, &keys)))
        .or_else(|| words.iter().position(|name| ends_one_of(name, &headings)))?;
    Some(words.swap_remove(index))
}

/// The name that `word` of a message writes, `resource.tasks[].interval_ms`, `io.drivers[1]` or
/// `poll_interval_ms`. The brackets of a heading around it, `[[connections]]`, a `[]` at its end
/// and a full stop after it are left out. `None` for a word that is no name.
fn name_of_word(word: &str) -> Option<Name> {
    let mut word = word.trim_start_matches('[').trim_end_matches('.');
    while word.ends_with(']') && word.matches(']').count() > word.matches('[').count() {
        word = &word[..word.len() - 1];
    }
    let word = word.strip_suffix("[]").unwrap_or(word);
    let mut parts = Vec::new();
    for part in word.split('.') {
        let (name, place) = match part.split_once('[') {
            Some((name, rest)) => {
                let inside = rest.strip_suffix(']')?;
                let place = if inside.is_empty() {
                    None
                } else {
                    Some(inside.parse().ok()?)
                };
                (name, place)
            }
            None => (part, None),
        };
        let bare = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if name.is_empty() || !name.chars().all(bare) {
            return None;
        }
        parts.push((name.to_owned(), place));
    }
    let dotted = parts.len() > 1;
    Some(Name { parts, dotted })
}

/// The texts that `message` quotes in `'`, `"` or `` ` ``.
fn quoted_texts(message: &str) -> Vec<&str> {
    let mut texts = Vec::new();
    let mut rest = message;
    while let Some(open) = rest.find(['\'', '"', '`']) {
        let quote = rest[open..].chars().next().unwrap_or('\'');
        let after = &rest[open + 1..];
        let Some(close) = after.find(quote) else {
            break;
        };
        texts.push(&after[..close]);
        rest = &after[close + 1..];
    }
    texts
}

/// The key whose text the message quotes, where the document has one such key.
fn key_of_quoted_text(entries: &Entries, quoted: &[&str]) -> Option<Range<usize>> {
    let mut keys = entries
        .strings
        .iter()
        .filter(|(_, _, text)| quoted.contains(&text.as_str()))
        .filter_map(|(path, start, _)| {
            entries
                .keys
                .iter()
                .rev()
                .find(|(key, name)| key == path && name.end <= *start)
                .map(|(_, name)| name.clone())
        });
    let key = keys.next()?;
    keys.next().is_none().then_some(key)
}

/// The text in a list of the document that the message quotes, where the document's lists hold one
/// such text, such as a plant's `command_sources` in `simulation.toml`.
fn element_of_quoted_text(entries: &Entries, quoted: &[&str]) -> Option<Range<usize>> {
    let mut elements = entries
        .texts
        .iter()
        .filter(|text| text.element && quoted.contains(&text.text.as_str()))
        .map(|text| text.bytes.clone());
    let element = elements.next()?;
    elements.next().is_none().then_some(element)
}

/// The entries of the document's lists: each `[[...]]` heading's table, up to the next heading
/// that is not inside it, and each inline table that is an element of a list.
struct Lists {
    entries: Vec<(Vec<String>, Range<usize>)>,
}

impl Lists {
    fn new(length: usize, entries: &Entries) -> Self {
        let mut lists: Vec<(Vec<String>, Range<usize>)> = entries.inline_entries.clone();
        for (index, heading) in entries.headings.iter().enumerate() {
            if !heading.list {
                continue;
            }
            let end = entries.headings[index + 1..]
                .iter()
                .find(|next| {
                    !(next.path.len() > heading.path.len() && next.path.starts_with(&heading.path))
                })
                .map_or(length, |next| next.start);
            lists.push((heading.path.clone(), heading.start..end));
        }
        lists.sort_by_key(|(_, bytes)| bytes.start);
        Self { entries: lists }
    }

    /// The bytes of the entry of the list `list` at place `place`, counted from 0.
    fn entry(&self, list: &[String], place: usize) -> Option<&Range<usize>> {
        self.entries
            .iter()
            .filter(|(path, _)| path.as_slice() == list)
            .map(|(_, bytes)| bytes)
            .nth(place)
    }

    /// The setting `names` as a message writes it, `connections[1].port`, with the place of each
    /// entry that holds the byte `at`, counted from 0 in the entry around it.
    fn numbered(&self, names: &[String], at: usize) -> String {
        let mut path = String::new();
        let mut around = 0..usize::MAX;
        for (index, name) in names.iter().enumerate() {
            let separator = if index == 0 { "" } else { "." };
            path.push_str(separator);
            path.push_str(name);
            let place = self
                .entries
                .iter()
                .filter(|(list, _)| list.as_slice() == &names[..=index])
                .filter(|(_, bytes)| around.contains(&bytes.start))
                .position(|(_, bytes)| bytes.contains(&at));
            if let Some(place) = place {
                path.push_str(&format!("[{place}]"));
                around = self
                    .entry(&names[..=index], place)
                    .cloned()
                    .unwrap_or(around);
            }
        }
        path
    }

    /// Whether `offset` is inside an entry of a list that holds a text that `quoted` names.
    fn in_entry_quoting(&self, offset: usize, entries: &Entries, quoted: &[&str]) -> bool {
        self.entries.iter().any(|(_, bytes)| {
            bytes.contains(&offset)
                && entries.strings.iter().any(|(_, start, text)| {
                    bytes.contains(start) && quoted.contains(&text.as_str())
                })
        })
    }

    /// The bytes of the heading or key that `name` names, by the rules of `place`; for a dotted
    /// name, the nearest section around it where the document does not have it once.
    fn place_of(&self, name: &Name, entries: &Entries, quoted: &[&str]) -> Option<Range<usize>> {
        let depths = if name.dotted {
            (1..=name.parts.len()).rev().collect()
        } else {
            vec![1]
        };
        for depth in depths {
            let places = self.places(name, depth, entries);
            if let [one] = places.as_slice() {
                return Some(one.clone());
            }
            let quoting: Vec<_> = places
                .iter()
                .filter(|place| self.in_entry_quoting(place.start, entries, quoted))
                .collect();
            if let [one] = quoting.as_slice() {
                return Some((*one).clone());
            }
        }
        None
    }

    /// The bytes of the last name of each heading and key whose names are the first `depth` of
    /// `name`'s (a single name: whose last name it is), inside the entry of each list that the
    /// name gives a place of.
    fn places(&self, name: &Name, depth: usize, entries: &Entries) -> Vec<Range<usize>> {
        let path = &name.path()[..depth];
        let matches = |names: &Vec<String>| {
            if name.dotted {
                names.as_slice() == path
            } else {
                names.last() == path.last()
            }
        };
        let mut places: Vec<Range<usize>> = entries
            .headings
            .iter()
            .filter(|heading| matches(&heading.path))
            .map(|heading| heading.name.clone())
            .chain(
                entries
                    .keys
                    .iter()
                    .filter(|(names, _)| matches(names))
                    .map(|(_, bytes)| bytes.clone()),
            )
            .collect();
        for (index, (_, place)) in name.parts[..depth].iter().enumerate() {
            let Some(place) = place else {
                continue;
            };
            let list = &name.path()[..=index];
            let Some(entry) = self.entry(list, *place) else {
                return Vec::new();
            };
            places.retain(|bytes| entry.contains(&bytes.start));
        }
        places.sort_by_key(|bytes| bytes.start);
        places
    }
}

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod tests;
