//! The line ends of a configuration file that the runtime edits in place (specification 11,
//! runtime configuration loading and validation contract). toml_edit lays out every line that it
//! writes with `\n`, the lines that an edit keeps among them, so an edit of a file written with
//! Windows' `\r\n` would leave it with `\n`, and a version control system would show each of its
//! lines as changed (checklist G564).

use std::ops::Range;

use toml_edit::visit::Visit;

/// `edited`, the text that toml_edit wrote for an edit of the text `text`, with the line ends of
/// `text`: where the first line of `text` ends with `\r\n`, each line of `edited` ends so too, and
/// otherwise `edited` stays as toml_edit wrote it, with `\n`. A line end within a string value
/// that spans lines belongs to the value, and stays as the value holds it. A text that does not
/// parse stays as it is, for its reader to refuse.
pub(crate) fn with_line_ends_of(text: &str, edited: String) -> String {
    if !first_line_ends_with_crlf(text) {
        return edited;
    }
    let Ok(document) = toml_edit::Document::parse(edited.as_str()) else {
        return edited;
    };
    let mut strings = MultiLineStrings {
        text: &edited,
        spans: Vec::new(),
    };
    strings.visit_table(document.as_table());
    let mut written = String::with_capacity(edited.len() + edited.matches('\n').count());
    let mut previous = None;
    for (index, character) in edited.char_indices() {
        if character == '\n'
            && previous != Some('\r')
            && !strings.spans.iter().any(|span| span.contains(&index))
        {
            written.push('\r');
        }
        written.push(character);
        previous = Some(character);
    }
    written
}

/// Whether the first line of `text` ends with `\r\n`.
fn first_line_ends_with_crlf(text: &str) -> bool {
    text.find('\n')
        .is_some_and(|end| text[..end].ends_with('\r'))
}

/// The spans in `text` of the string values that span lines, whose line ends are their own.
struct MultiLineStrings<'a> {
    text: &'a str,
    spans: Vec<Range<usize>>,
}

impl<'doc> Visit<'doc> for MultiLineStrings<'_> {
    fn visit_string(&mut self, node: &'doc toml_edit::Formatted<String>) {
        if let Some(span) = node.span()
            && self
                .text
                .get(span.clone())
                .is_some_and(|raw| raw.contains('\n'))
        {
            self.spans.push(span);
        }
    }
}

#[cfg(test)]
mod tests;
