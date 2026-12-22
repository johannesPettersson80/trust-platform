//! Every user-visible string of the panel, word for word. The view modules choose which text
//! applies; only these modules hold the words.

pub mod browse;
pub mod cards;
pub mod chips;
pub mod computers;
pub mod connections;
pub mod controller;
pub mod devices;
pub mod forms;
pub mod found;
pub mod graph;
pub mod issues;
pub mod loss;
pub mod plants;
pub mod search;
pub mod settings;
pub mod states;
pub mod story;

/// A runtime's name inside a sentence. Every runtime has a name of its own; the Simulator is a
/// thing: "connects when the Simulator starts".
#[must_use]
pub fn spoken(runtime: &str) -> String {
    if runtime == graph::SIMULATOR {
        format!("the {runtime}")
    } else {
        runtime.to_owned()
    }
}

/// `text` with a capital as its first letter.
#[must_use]
pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// [`spoken`] as the first words of a sentence.
#[must_use]
pub fn spoken_first(runtime: &str) -> String {
    if runtime == graph::SIMULATOR {
        format!("The {runtime}")
    } else {
        runtime.to_owned()
    }
}
