//! The comment lines of the examples' configuration files (specification 25 §12.5): a first line
//! that names the file, says what it is and links its reference page, and above the first heading
//! of each section that the file's description describes, the first sentence of the section's
//! description, as the hover gives it. The lines begin with `##`, and every other comment stays as
//! it is written. The examples' test keeps them and writes them.

use rustc_hash::FxHashSet;
use serde_json::Value;
use toml_parser::lexer::TokenKind;
use toml_parser::Source;

use super::describe;
use super::hover_text::split_default;
use super::key_path::{self, Entries, NamedKey};
use super::ConfigFile;

/// What begins each line that the descriptions give.
const MARK: &str = "##";

/// `text`, a document of `file` named `name`, with the comment lines that the descriptions give:
/// without every line that begins with `##`, then with the file's line first and each section's
/// line directly above its first heading, indented as the heading is.
pub(super) fn with_comments(file: &ConfigFile, name: &str, text: &str) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let text = without_described_lines(text);
    let (_, entries) = key_path::read(&text, text.len());
    let mut seen = FxHashSet::default();
    let mut above = Vec::new();
    for heading in &entries.headings {
        let line_start = text[..heading.start].rfind('\n').map_or(0, |at| at + 1);
        let indent = &text[line_start..heading.start];
        if !indent.chars().all(char::is_whitespace) {
            continue;
        }
        let Some((full_name, sentence)) =
            section_line(file, &heading.path, heading.start, &entries)
        else {
            continue;
        };
        if seen.insert(full_name) {
            above.push((line_start, format!("{indent}{MARK} {sentence}{newline}")));
        }
    }
    let mut written = format!(
        "{MARK} {name}: {}. Reference: {}{newline}",
        file.summary, file.reference
    );
    let mut copied = 0;
    for (line_start, line) in above {
        written.push_str(&text[copied..line_start]);
        written.push_str(&line);
        copied = line_start;
    }
    written.push_str(&text[copied..]);
    written
}

/// `text` without the comment lines that begin with `##`, each with its line break.
fn without_described_lines(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut copied = 0;
    let mut line_start = Some(0);
    let mut dropping = None;
    for token in Source::new(text).lex() {
        let span = token.span();
        match token.kind() {
            TokenKind::Newline => {
                if let Some(start) = dropping.take() {
                    kept.push_str(&text[copied..start]);
                    copied = span.end();
                }
                line_start = Some(span.end());
            }
            TokenKind::Whitespace => {}
            TokenKind::Comment if text[span.start()..span.end()].starts_with(MARK) => {
                dropping = line_start;
                line_start = None;
            }
            _ => line_start = None,
        }
    }
    if let Some(start) = dropping {
        kept.push_str(&text[copied..start]);
        copied = text.len();
    }
    kept.push_str(&text[copied..]);
    kept
}

/// The name of the section that the heading of `path` at byte `start` heads, as the hover names
/// it, or of the table that holds it where its line is the table's, and its line. Below a driver's
/// `params` in `io.toml`, the driver describes the section. `None` where nothing describes it.
fn section_line(
    file: &ConfigFile,
    path: &[String],
    start: usize,
    entries: &Entries,
) -> Option<(String, String)> {
    let key = NamedKey {
        path: path.to_vec(),
        start,
        end: start,
    };
    match (file.settings_below)(&key, entries) {
        Some((parent, schema)) if parent < path.len() => {
            let parent_name = describe::full_name(&file.schema, &path[..parent])?;
            line_of(&schema, &path[parent..], &parent_name)
        }
        _ => line_of(&file.schema, path, ""),
    }
}

/// The name of the section `path` below `parent` in the table that `root` describes and its line:
/// the first sentence of its description. A section that the user names, such as `[tasks.Fast]`
/// in `trust.toml`, whose own schema says nothing, has the line of the table that holds such
/// sections, under the table's name, as each entry of a list has the list's.
fn line_of(root: &Value, path: &[String], parent: &str) -> Option<(String, String)> {
    let (name, property, _) = describe::walk(root, path, parent)?;
    if let Some(sentence) = first_sentence(describe::description(property)) {
        return Some((name, sentence));
    }
    let (last, above) = path.split_last()?;
    if above.is_empty() {
        return None;
    }
    let (table_name, table, _) = describe::walk(root, above, parent)?;
    let holds = describe::table_of(root, table);
    let named = holds
        .get("properties")
        .and_then(|keys| keys.get(last))
        .is_none()
        && holds
            .get("additionalProperties")
            .is_some_and(Value::is_object);
    if !named {
        return None;
    }
    Some((table_name, first_sentence(describe::description(table))?))
}

/// The first sentence of `description` on one line, without its `Absent:` sentence: up to the
/// first period or colon outside a code span that white space or the end follows, ending with a
/// period. `None` for an empty description.
fn first_sentence(description: &str) -> Option<String> {
    let (text, _) = split_default(description);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    let mut in_code = false;
    let mut characters = text.char_indices().peekable();
    while let Some((at, character)) = characters.next() {
        match character {
            '`' => in_code = !in_code,
            '.' | ':'
                if !in_code
                    && characters
                        .peek()
                        .is_none_or(|(_, next)| next.is_whitespace()) =>
            {
                return Some(format!("{}.", &text[..at]));
            }
            _ => {}
        }
    }
    Some(format!("{text}."))
}

#[cfg(test)]
#[path = "comments_tests.rs"]
mod tests;
