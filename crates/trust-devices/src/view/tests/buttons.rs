//! Specification 25 §5.11: the same button has the same words wherever it stands, and none of them
//! holds a name, a number or an address. Every recorded view, form and list of variables is searched
//! for buttons, so that a new one with words of its own fails here.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

use crate::texts::buttons::ALL;

/// The recorded answers, which hold names of 50 characters, addresses and ports.
const RECORDED: [&str; 3] = ["devices_view", "devices_forms", "devices_browse"];

/// Whether an entry of `list` is something that the user chooses and not a button: a runtime, or the
/// place and the kinds of a search. It carries the name of what it chooses.
fn is_a_choice(list: &str) -> bool {
    matches!(list, "runtime_choices" | "from" | "kinds")
}

fn look(at: &str, value: &Value, wrong: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            let button = object.contains_key("op") && object.contains_key("emphasis");
            let label = object.get("label").and_then(Value::as_str);
            if let Some(label) = label.filter(|_| button) {
                let question = object
                    .get("confirm")
                    .and_then(|question| question.get("confirm"))
                    .and_then(Value::as_str);
                for word in std::iter::once(label).chain(question) {
                    if !ALL.contains(&word) {
                        wrong.push(format!("{at}: `{word}`"));
                    }
                }
            }
            for (key, value) in object.iter().filter(|(key, _)| !is_a_choice(key)) {
                look(&format!("{at}/{key}"), value, wrong);
            }
        }
        Value::Array(entries) => {
            for (index, entry) in entries.iter().enumerate() {
                look(&format!("{at}/{index}"), entry, wrong);
            }
        }
        _ => {}
    }
}

/// The recorded answers of `folder`, each with its file name.
fn recorded(folder: &str) -> Vec<(String, Value)> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(folder);
    fs::read_dir(&folder)
        .expect("the recorded answers")
        .map(|file| {
            let path = file.expect("a recorded answer").path();
            let text = fs::read_to_string(&path).expect("a recorded answer");
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (
                name.into_owned(),
                serde_json::from_str(&text).expect("JSON"),
            )
        })
        .collect()
}

/// The words on the picture of `view`: on the lines and on the cards of the runtimes.
fn on_the_picture(view: &Value) -> BTreeSet<&str> {
    let mut words = BTreeSet::new();
    for computer in view["computers"].as_array().into_iter().flatten() {
        for runtime in computer["runtimes"].as_array().into_iter().flatten() {
            for key in ["branches", "built_in", "services"] {
                for shown in runtime[key].as_array().into_iter().flatten() {
                    words.extend(shown["label"].as_str());
                }
            }
        }
    }
    for shared in view["shared"].as_array().into_iter().flatten() {
        for wire in shared["wires"].as_array().into_iter().flatten() {
            words.extend(wire["label"].as_str());
        }
    }
    for wire in view["peers"].as_array().into_iter().flatten() {
        words.extend(wire["label"].as_str());
    }
    words
}

/// Specification 25 §5.11: the filter offers what the picture shows, by the words that stand there.
/// Catches `Discovery` and `OPC UA client`, which the user finds nowhere.
#[test]
fn the_filter_offers_the_words_of_the_picture() {
    let mut read = 0;
    for (name, view) in recorded("devices_view") {
        let shown = on_the_picture(&view);
        for offered in view["filter"]["protocols"].as_array().into_iter().flatten() {
            let word = offered["label"].as_str().expect("a word");
            assert!(shown.contains(word), "{name}: `{word}` is not in {shown:?}");
            read += 1;
        }
    }
    assert!(read > 20, "only {read} words were read");
}

/// Specification 25 §5.4: a kind of connection has one word, on its line, on the runtime's card and
/// in the list. Catches `GPIO` in the list beside `Pins` on the card, and `ADS client` beside `ADS`.
#[test]
fn a_kind_has_one_word_everywhere() {
    let mut words: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut note = |kind: &Value, word: &Value| {
        let kind = kind.as_str().expect("a protocol").to_owned();
        let word = word.as_str().expect("a word").to_owned();
        words.entry(kind).or_default().insert(word);
    };
    for (_, view) in recorded("devices_view") {
        for row in view["list"]["rows"].as_array().into_iter().flatten() {
            let (kind, word) = (&row["symbol"]["protocol"], &row["cells"]["type"]);
            // What is built in says so there, and its word is its name.
            if !kind.is_null() && word != "Built-in I/O" {
                note(kind, word);
            }
        }
        for computer in view["computers"].as_array().into_iter().flatten() {
            for runtime in computer["runtimes"].as_array().into_iter().flatten() {
                for list in ["branches", "built_in", "services"] {
                    for shown in runtime[list].as_array().into_iter().flatten() {
                        note(&shown["protocol"], &shown["label"]);
                    }
                }
            }
        }
    }
    assert!(words.len() > 10, "{words:?}");
    for (kind, words) in words {
        assert_eq!(words.len(), 1, "{kind}: {words:?}");
    }
}

/// Specification 25 §5.12: what is needed now and then says what it does, under its button. Catches
/// `Identify` and `Set as run target` that nobody understands without a manual.
#[test]
fn every_entry_of_more_says_what_it_does() {
    let mut read = 0;
    for (name, view) in recorded("devices_view") {
        let explained = view["explanations"].as_object().expect("the explanations");
        let mut lists = Vec::new();
        for computer in view["computers"].as_array().into_iter().flatten() {
            lists.push(&computer["inspector"]["secondary"]);
            for runtime in computer["runtimes"].as_array().into_iter().flatten() {
                lists.push(&runtime["inspector"]["secondary"]);
                for connection in runtime["connections"].as_array().into_iter().flatten() {
                    lists.push(&connection["inspector"]["secondary"]);
                }
            }
        }
        for action in lists
            .into_iter()
            .flat_map(|list| list.as_array().into_iter().flatten())
        {
            let id = action["id"].as_str().expect("its identity");
            // `Remove from the canvas` and `Remove from the project` say it themselves.
            let says_where = action["label"]
                .as_str()
                .is_some_and(|word| word.starts_with("Remove from the "));
            assert!(
                explained.contains_key(id) || (id == "remove" && says_where),
                "{name}: `{id}` is not explained"
            );
            read += 1;
        }
    }
    assert!(read > 40, "only {read} entries were read");
}

/// Catches `Start Filling`, `Add to the Simulator`, `Add 7 variables` and `Use port 9901`.
#[test]
fn every_button_has_a_word_of_the_one_list() {
    let mut wrong = Vec::new();
    let mut read = 0;
    for (name, value) in RECORDED.iter().flat_map(|folder| recorded(folder)) {
        look(&name, &value, &mut wrong);
        read += 1;
    }
    assert!(read > 40, "only {read} recorded answers were read");
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A word that no button uses any more would let a wrong one through, and a long one breaks its row.
#[test]
fn the_list_holds_short_words_once() {
    for (index, word) in ALL.iter().enumerate() {
        assert!(!ALL[..index].contains(word), "{word} stands twice");
        assert!(word.chars().count() <= 30, "{word} is too long");
        assert!(!word.ends_with('.'), "{word} is a sentence");
    }
}
