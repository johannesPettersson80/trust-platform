//! What completion offers in a configuration document (specification 14 §6.6.12; specification
//! 25 §12.4): in a heading, the file's sections; at a key, the keys that its table takes and does
//! not give yet; in a value, the setting's fixed choices, `true` and `false`, and its default. All
//! of it comes from the file's schema, which the hover reads too, and the item of a heading or key
//! carries the key's hover.

use std::ops::Range;

use rustc_hash::FxHashSet;
use serde_json::Value;

use super::describe::{self, Choice, Kind};
use super::hover_text::split_default;
use super::key_path::{self, Entries, NamedKey, Place};
use super::{key_hover, ConfigFile};

/// The deepest nesting of sections whose headings are offered.
const MAX_DEPTH: usize = 16;

/// What an item offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OfferKind {
    /// A key whose value is not a section.
    Setting,
    /// A heading, or a key whose value is a section or a table of names.
    Section,
    /// A value of a setting of fixed choices.
    Choice,
    /// `true`, `false` or a default value.
    Value,
}

/// One item of completion, before its bytes in the document become a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Offer {
    /// What the list shows: the key's name, the heading or the value as the file writes it.
    pub(super) label: String,
    pub(super) kind: OfferKind,
    /// The kind of value and whether the file must give it, or `default` for a default value.
    pub(super) detail: Option<String>,
    /// The hover of a heading or key, or what a fixed choice means, as Markdown.
    pub(super) documentation: Option<String>,
    /// What replaces the bytes that completion answers for: a snippet where `snippet` is set.
    pub(super) text: String,
    pub(super) snippet: bool,
    /// Whether the client asks for completion again after the edit, for a setting with values to
    /// offer or a key whose value is a section.
    pub(super) again: bool,
    /// Whether the item is selected first: a setting's default.
    pub(super) preselect: bool,
}

/// What completion offers at byte `offset` of `text`, a document of `file`, and the bytes that
/// each item replaces. `None` where the place takes nothing.
pub(super) fn offers(
    file: &ConfigFile,
    text: &str,
    offset: usize,
) -> Option<(Range<usize>, Vec<Offer>)> {
    let (place, entries) = key_path::place(text, offset);
    let (bytes, offers) = match place {
        Place::Heading { start } => (
            heading_bytes(text, start, offset),
            headings(file, &entries, start, offset),
        ),
        Place::Key {
            table,
            name,
            inline,
        } => {
            let bounds = match inline {
                Some(bytes) => bytes,
                None => section_bytes(&entries, &table, offset, text.len()),
            };
            let equals_follows = text[name.end..line_end(text, name.end)]
                .trim_start()
                .starts_with('=');
            let given = given(&entries, &table, &bounds, name.start);
            let offers = keys(file, &entries, &table, &given, equals_follows, offset);
            (name, offers)
        }
        Place::Value { key, token } => {
            let space = if text[..token.start].ends_with('=') {
                " "
            } else {
                ""
            };
            (token, values(file, &entries, &key, space, offset))
        }
        Place::Elsewhere => return None,
    };
    (!offers.is_empty()).then_some((bytes, offers))
}

/// The byte where the line that holds byte `at` of `text` ends.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |found| at + found)
}

/// The bytes of the heading that begins at byte `start` and holds byte `offset`: up to the `]` or
/// `]]` after the offset on its line, before a comment, or else up to the end of the name at the
/// offset.
fn heading_bytes(text: &str, start: usize, offset: usize) -> Range<usize> {
    let line = &text[offset..line_end(text, offset)];
    let line = line.split('#').next().unwrap_or_default();
    let end = match line.find(']') {
        Some(close) => {
            let after = &line[close..];
            let brackets = after.len() - after.trim_start_matches(']').len();
            close + brackets.min(2)
        }
        None => line
            .find(|character: char| character.is_whitespace())
            .unwrap_or(line.len()),
    };
    start..offset + end
}

/// A section of a file that a heading may name.
struct Section {
    path: Vec<String>,
    /// Whether it is a list of sections, `[[...]]`.
    list: bool,
    /// Whether a list of sections holds it, so that each of the list's entries may have it.
    in_list: bool,
}

/// The headings of the sections of `file`, besides a `[...]` that a heading of the document other
/// than the one at byte `start` gives, unless a list of sections holds it.
fn headings(file: &ConfigFile, entries: &Entries, start: usize, offset: usize) -> Vec<Offer> {
    let mut sections = Vec::new();
    collect_sections(
        &file.schema,
        &file.schema,
        &mut Vec::new(),
        false,
        &mut sections,
    );
    sections
        .into_iter()
        .filter(|section| {
            section.list
                || section.in_list
                || !entries
                    .headings
                    .iter()
                    .any(|heading| heading.path == section.path && heading.start != start)
        })
        .map(|section| {
            let names: Vec<String> = section.path.iter().map(|name| key_text(name)).collect();
            let label = if section.list {
                format!("[[{}]]", names.join("."))
            } else {
                format!("[{}]", names.join("."))
            };
            let detail = describe::walk(&file.schema, &section.path, "")
                .and_then(|(_, property, required)| detail(&file.schema, property, required));
            let key = NamedKey {
                path: section.path,
                start: offset,
                end: offset,
            };
            Offer {
                text: label.clone(),
                label,
                kind: OfferKind::Section,
                detail,
                documentation: key_hover(file, &key, entries),
                snippet: false,
                again: false,
                preselect: false,
            }
        })
        .collect()
}

/// Adds the sections of the table that `schema` describes, at the names `path`, to `found`: each
/// section, table of names and list of sections, followed by those below it, in the order of their
/// names. A name that the user chooses has no heading to offer.
fn collect_sections(
    root: &Value,
    schema: &Value,
    path: &mut Vec<String>,
    in_list: bool,
    found: &mut Vec<Section>,
) {
    if path.len() >= MAX_DEPTH {
        return;
    }
    let Some(properties) = describe::table_of(root, schema)
        .get("properties")
        .and_then(Value::as_object)
    else {
        return;
    };
    for (name, property) in properties {
        path.push(name.clone());
        match Kind::of(root, property) {
            Some(Kind::Section | Kind::Names(_)) => {
                found.push(Section {
                    path: path.clone(),
                    list: false,
                    in_list,
                });
                collect_sections(root, property, path, in_list, found);
            }
            Some(Kind::List(item)) if *item == Kind::Section => {
                found.push(Section {
                    path: path.clone(),
                    list: true,
                    in_list,
                });
                if let Some(items) = describe::resolved(root, property).get("items") {
                    collect_sections(root, items, path, true, found);
                }
            }
            _ => {}
        }
        path.pop();
    }
}

/// `name` as a key of a heading writes it: bare where TOML allows it, else in quotes.
fn key_text(name: &str) -> String {
    let bare = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'));
    if bare {
        name.to_owned()
    } else {
        serde_json::to_string(name).unwrap_or_else(|_| name.to_owned())
    }
}

/// The detail of a key's item: the kind of value that `property` takes and whether the file must
/// give it, as the key's hover says them on its first line, in plain text.
fn detail(root: &Value, property: &Value, required: bool) -> Option<String> {
    let kind = Kind::of(root, property)?;
    Some(format!(
        "{} · {}",
        kind.singular().replace('`', ""),
        if required { "required" } else { "optional" }
    ))
}

/// The part of the document that holds the table `table` at byte `offset`: from the last heading
/// before the offset up to the next heading that is not below the table or that is the table's
/// own, such as the next entry of a list; before the first heading, the whole document.
fn section_bytes(entries: &Entries, table: &[String], offset: usize, end: usize) -> Range<usize> {
    let current = entries
        .headings
        .iter()
        .rposition(|heading| heading.start <= offset);
    let start = current.map_or(0, |index| entries.headings[index].start);
    let next = entries
        .headings
        .iter()
        .skip(current.map_or(0, |index| index + 1))
        .find(|heading| !(heading.path.len() > table.len() && heading.path.starts_with(table)));
    start..next.map_or(end, |heading| heading.start)
}

/// The names that the table `table` gives already in `bounds`: the first name below the table of
/// each key and heading there, besides the key whose name begins at byte `at`.
fn given<'e>(
    entries: &'e Entries,
    table: &[String],
    bounds: &Range<usize>,
    at: usize,
) -> FxHashSet<&'e str> {
    let below = |path: &'e [String]| {
        (path.len() > table.len() && path.starts_with(table)).then(|| path[table.len()].as_str())
    };
    let keys = entries
        .keys
        .iter()
        .filter(|(_, name)| bounds.contains(&name.start) && name.start != at)
        .filter_map(|(path, _)| below(path));
    let headings = entries
        .headings
        .iter()
        .filter(|heading| bounds.contains(&heading.start))
        .filter_map(|heading| below(&heading.path));
    keys.chain(headings).collect()
}

/// The table that the key `path` names in a file whose settings `root` describes: for a list of
/// sections, the table of each entry, and for no names, the file's own.
fn table_at<'s>(root: &'s Value, path: &[String]) -> Option<&'s Value> {
    let schema = if path.is_empty() {
        root
    } else {
        describe::walk(root, path, "")?.1
    };
    let resolved = describe::resolved(root, schema);
    let schema = if describe::has_type(resolved, "array") {
        resolved.get("items")?
    } else {
        schema
    };
    Some(describe::table_of(root, schema))
}

/// The keys of the table `table` that it does not give yet: below a driver's `params` in `io.toml`,
/// the keys that the driver describes. Where an `=` follows the key at the position, an item
/// writes the name alone; else a key whose value is a section or a table of names writes an inline
/// table, and one whose value is a list of sections a list of one inline table, with the cursor in
/// the braces, as the examples write them.
fn keys(
    file: &ConfigFile,
    entries: &Entries,
    table: &[String],
    given: &FxHashSet<&str>,
    equals_follows: bool,
    offset: usize,
) -> Vec<Offer> {
    let key = |path: Vec<String>| NamedKey {
        path,
        start: offset,
        end: offset,
    };
    let below = (file.settings_below)(&key(table.to_vec()), entries);
    let (root, path) = match &below {
        Some((parent, schema)) => (schema, &table[*parent..]),
        None => (&*file.schema, table),
    };
    let Some(section) = table_at(root, path) else {
        return Vec::new();
    };
    let Some(properties) = section.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    properties
        .iter()
        .filter(|(name, _)| !given.contains(name.as_str()))
        .map(|(name, property)| {
            let kind = Kind::of(root, property);
            let list = matches!(&kind, Some(Kind::List(item)) if **item == Kind::Section);
            let table_value = matches!(kind, Some(Kind::Section | Kind::Names(_)));
            let written = key_text(name);
            let (text, snippet) = if equals_follows {
                (written, false)
            } else if list {
                (format!("{written} = [{{ $0 }}]"), true)
            } else if table_value {
                (format!("{written} = {{ $0 }}"), true)
            } else {
                (format!("{written} = "), false)
            };
            let again = !equals_follows
                && (kind == Some(Kind::Section)
                    || list
                    || !value_offers(root, property).is_empty());
            Offer {
                label: name.clone(),
                kind: if table_value || list {
                    OfferKind::Section
                } else {
                    OfferKind::Setting
                },
                detail: detail(root, property, describe::is_required(section, name)),
                documentation: key_hover(
                    file,
                    &key([table, std::slice::from_ref(name)].concat()),
                    entries,
                ),
                text,
                snippet,
                again,
                preselect: false,
            }
        })
        .collect()
}

/// The values of the setting `key`, each after `space`: below a driver's `params` in `io.toml`, of
/// the setting that the driver describes.
fn values(
    file: &ConfigFile,
    entries: &Entries,
    key: &[String],
    space: &str,
    offset: usize,
) -> Vec<Offer> {
    let named = NamedKey {
        path: key.to_vec(),
        start: offset,
        end: offset,
    };
    let below = (file.settings_below)(&named, entries);
    let setting = match &below {
        Some((parent, schema)) if *parent < key.len() => {
            describe::walk(schema, &key[*parent..], "").map(|(_, property, _)| (schema, property))
        }
        Some(_) => None,
        None => {
            describe::walk(&file.schema, key, "").map(|(_, property, _)| (&*file.schema, property))
        }
    };
    let Some((root, property)) = setting else {
        return Vec::new();
    };
    value_offers(root, property)
        .into_iter()
        .map(|value| Offer {
            text: format!("{space}{}", value.text),
            label: value.text,
            kind: value.kind,
            detail: value.default.then(|| "default".to_owned()),
            documentation: value.meaning,
            snippet: false,
            again: false,
            preselect: value.default,
        })
        .collect()
}

/// A value that a setting takes, as the file writes it.
struct ValueOffer {
    text: String,
    /// What a fixed choice means, when the schema says it.
    meaning: Option<String>,
    /// Whether it is the setting's default.
    default: bool,
    kind: OfferKind,
}

/// The values of the setting that `property` describes: its fixed choices, or `true` and `false`
/// for a `true` or `false` setting, and its default, first where it is none of them.
fn value_offers(root: &Value, property: &Value) -> Vec<ValueOffer> {
    let kind = Kind::of(root, property);
    let choices = describe::choices(root, property);
    let default = split_default(describe::description(property))
        .1
        .and_then(|default| default_value(&default, kind.as_ref(), &choices));
    let is_default = |value: &str| default.as_deref() == Some(value);
    let mut offers: Vec<ValueOffer> = if !choices.is_empty() {
        choices
            .into_iter()
            .map(|choice| ValueOffer {
                default: is_default(&choice.value),
                text: choice.value,
                meaning: choice.meaning,
                kind: OfferKind::Choice,
            })
            .collect()
    } else if kind == Some(Kind::Boolean) {
        ["true", "false"]
            .into_iter()
            .map(|value| ValueOffer {
                text: value.to_owned(),
                meaning: None,
                default: is_default(value),
                kind: OfferKind::Value,
            })
            .collect()
    } else {
        Vec::new()
    };
    if let Some(default) = default
        && !offers.iter().any(|offer| offer.text == default)
    {
        offers.insert(
            0,
            ValueOffer {
                text: default,
                meaning: None,
                default: true,
                kind: OfferKind::Value,
            },
        );
    }
    offers
}

/// The default of a setting as the file writes it, where `default`, what its description's
/// `Absent:` sentence says, is one value in a code span: the value of the fixed choice that it
/// names; the value as it is, where TOML reads it as a value of the setting's kind; or else, for a
/// text, the text in quotes. `None` for any other default.
fn default_value(default: &str, kind: Option<&Kind>, choices: &[Choice]) -> Option<String> {
    let value = default
        .strip_suffix('.')
        .unwrap_or(default)
        .strip_prefix('`')?
        .strip_suffix('`')?;
    if value.contains('`') {
        return None;
    }
    if let Some(choice) = choices
        .iter()
        .find(|choice| choice.value == value || choice.text.as_deref() == Some(value))
    {
        return Some(choice.value.clone());
    }
    let kind = kind?;
    let read = toml::from_str::<toml::Table>(&format!("value = {value}"))
        .ok()
        .and_then(|mut table| table.remove("value"));
    if read.as_ref().is_some_and(|read| takes(kind, read)) {
        return Some(value.to_owned());
    }
    takes_text(kind)
        .then(|| serde_json::to_string(value).ok())
        .flatten()
}

/// Whether a setting of `kind` takes `value`.
fn takes(kind: &Kind, value: &toml::Value) -> bool {
    match (kind, value) {
        (Kind::Text, toml::Value::String(_))
        | (Kind::WholeNumber, toml::Value::Integer(_))
        | (Kind::Number, toml::Value::Integer(_) | toml::Value::Float(_))
        | (Kind::Boolean, toml::Value::Boolean(_)) => true,
        (Kind::List(item), toml::Value::Array(values)) => {
            values.iter().all(|value| takes(item, value))
        }
        (Kind::Either(kinds), value) => kinds.iter().any(|kind| takes(kind, value)),
        _ => false,
    }
}

/// Whether a setting of `kind` takes a text.
fn takes_text(kind: &Kind) -> bool {
    match kind {
        Kind::Text => true,
        Kind::Either(kinds) => kinds.iter().any(takes_text),
        _ => false,
    }
}

#[cfg(test)]
#[path = "completion_tests.rs"]
mod tests;
