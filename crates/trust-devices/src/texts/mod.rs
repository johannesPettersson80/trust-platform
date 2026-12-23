//! Every user-visible string of the panel, word for word. The view modules choose which text
//! applies; only these modules hold the words.

pub mod browse;
pub mod buttons;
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
pub mod traffic;

/// The most names that a sentence holds; of more it says how many are left.
const NAMES: usize = 6;

/// Names in a sentence: `Oven, Press line and Mixer`, `Oven, Press, Mixer, Dryer, Packer and 4 more`.
#[must_use]
pub fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [name] => (*name).to_owned(),
        [first @ .., last] if names.len() <= NAMES => format!("{} and {last}", first.join(", ")),
        names => {
            let (named, left) = names.split_at(NAMES - 1);
            format!("{} and {} more", named.join(", "), left.len())
        }
    }
}

/// A runtime inside a sentence: `the Simulator`, `the runtime Filling`.
#[must_use]
pub fn spoken(runtime: &str) -> String {
    if runtime == graph::SIMULATOR {
        format!("the {runtime}")
    } else {
        format!("the runtime {runtime}")
    }
}

/// A runtime as the subject of a sentence: `The Simulator`, `The runtime Filling`. Its bare name could
/// mean anything, as `Filling` does.
#[must_use]
pub fn subject(runtime: &str) -> String {
    if runtime == graph::SIMULATOR {
        format!("The {runtime}")
    } else {
        format!("The runtime {runtime}")
    }
}
