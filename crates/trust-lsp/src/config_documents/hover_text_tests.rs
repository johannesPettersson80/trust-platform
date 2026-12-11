//! The default and the first sentence of a description (specification 25 §12.2). Each expected
//! text is cut from its description by hand.

use super::{first_sentence, split_default};

fn split(description: &str) -> (String, Option<String>) {
    split_default(description)
}

/// The sentence that begins with `Absent:` leaves the description and becomes the default, without
/// its mark. Wrong behaviour caught: the default left in the text, so the hover says it twice, or
/// the mark kept in the default.
#[test]
fn the_absent_sentence_becomes_the_default() {
    assert_eq!(
        split("Who may use the web pages and the API. Absent: `local`."),
        (
            "Who may use the web pages and the API.".to_owned(),
            Some("`local`.".to_owned())
        )
    );
    assert_eq!(
        split("Absent: `false`."),
        (String::new(), Some("`false`.".to_owned()))
    );
}

/// A full stop inside a code span, as in an address or a file name, ends no sentence, and a
/// sentence that runs over several lines of the description is cut whole. Wrong behaviour caught:
/// `0.0.0.0:8080` cut at its first full stop, so the default loses its address.
#[test]
fn a_full_stop_inside_code_ends_no_sentence() {
    assert_eq!(
        split(
            "The address and port the web server listens on, written `host:port`. Absent: \
             `0.0.0.0:8080`,\nevery network interface."
        ),
        (
            "The address and port the web server listens on, written `host:port`.".to_owned(),
            Some("`0.0.0.0:8080`,\nevery network interface.".to_owned())
        )
    );
}

/// A paragraph without a default is kept as it is written, line breaks and all; each paragraph
/// with one gives its default, in their order. Wrong behaviour caught: a paragraph of another
/// reader's description reflowed or dropped, or only the first of two defaults kept.
#[test]
fn every_paragraph_keeps_its_text_and_gives_its_default() {
    assert_eq!(
        split("Which rules apply,\nas written.\n\nThe build's profile. Absent: `iec`."),
        (
            "Which rules apply,\nas written.\n\nThe build's profile.".to_owned(),
            Some("`iec`.".to_owned())
        )
    );
    assert_eq!(
        split("Mine. Absent: one.\n\nTheirs. Absent: two."),
        ("Mine.\n\nTheirs.".to_owned(), Some("one. two.".to_owned()))
    );
    assert_eq!(
        split("No default here. Nor here."),
        ("No default here. Nor here.".to_owned(), None)
    );
}

/// The first sentence ends at the first full stop outside a code span that white space follows.
/// Wrong behaviour caught: a list of settings that shows a whole description, or a first sentence
/// cut inside `trust-lsp.toml`.
#[test]
fn the_first_sentence_ends_at_the_first_full_stop_outside_code() {
    assert_eq!(
        first_sentence("The server certificate, a PEM file. Needed unless `mode` is `disabled`."),
        "The server certificate, a PEM file."
    );
    assert_eq!(
        first_sentence("Read from `trust-lsp.toml` at start. Then kept."),
        "Read from `trust-lsp.toml` at start."
    );
    assert_eq!(first_sentence("No full stop"), "No full stop");
    assert_eq!(first_sentence(""), "");
}
