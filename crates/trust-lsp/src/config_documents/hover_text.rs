//! The parts of a configuration hover's text (specification 25 §12.2): a description without the
//! sentence that says what happens when the file leaves the key out, which the hover shows on a
//! line of its own as the key's default, and the first sentence of a description, which a
//! section's list of settings shows for each setting.

/// The words that begin the sentence of a description that says what happens when the file leaves
/// the key out.
const DEFAULT_MARK: &str = "Absent:";

/// `description` without its default, and the default: what each sentence that begins with
/// `Absent:` says, in their order. A paragraph without such a sentence is kept as it is written.
pub(super) fn split_default(description: &str) -> (String, Option<String>) {
    let mut paragraphs = Vec::new();
    let mut defaults = Vec::new();
    for paragraph in description.split("\n\n") {
        let sentences = sentences(paragraph);
        if !sentences
            .iter()
            .any(|sentence| sentence.starts_with(DEFAULT_MARK))
        {
            paragraphs.push(paragraph.trim().to_owned());
            continue;
        }
        let mut kept = Vec::new();
        for sentence in sentences {
            match sentence.strip_prefix(DEFAULT_MARK) {
                Some(default) => defaults.push(default.trim().to_owned()),
                None => kept.push(sentence),
            }
        }
        paragraphs.push(kept.join(" "));
    }
    paragraphs.retain(|paragraph| !paragraph.is_empty());
    let default = (!defaults.is_empty()).then(|| defaults.join(" "));
    (paragraphs.join("\n\n"), default)
}

/// The first sentence of `text`, or nothing for an empty text.
pub(super) fn first_sentence(text: &str) -> &str {
    sentences(text).into_iter().next().unwrap_or_default()
}

/// The sentences of `text`, each without the white space around it: a sentence ends at a full stop
/// outside a code span that white space or the end of the text follows, so that `0.0.0.0:8080`
/// or `trust-lsp.toml` ends none.
fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut in_code = false;
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        match character {
            '`' => in_code = !in_code,
            '.' if !in_code
                && characters
                    .peek()
                    .is_none_or(|(_, next)| next.is_whitespace()) =>
            {
                let sentence = text[start..=index].trim();
                if !sentence.is_empty() {
                    found.push(sentence);
                }
                start = index + 1;
            }
            _ => {}
        }
    }
    let rest = text[start..].trim();
    if !rest.is_empty() {
        found.push(rest);
    }
    found
}

#[cfg(test)]
#[path = "hover_text_tests.rs"]
mod tests;
