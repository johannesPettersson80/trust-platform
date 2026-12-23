//! The settings that a chip keeps of its own (specification 34 TARGET-02), in the same view as those
//! of a file: read from the chip, checked as the chip checks them, and stored in it. A chip whose
//! program runs restarts for a save, which the user is asked about first.

use serde_json::Value;
use trust_devices::chip::{self, ChipSettings, Refusal};
use trust_devices::settings::SettingsScope;
use trust_devices::texts::{chips as texts, forms::CANCEL};
use trust_devices::view::types::Confirm;
use trust_devices::words;

use super::documents::Document;
use super::revision::{Moved, Revision};
use super::{show, Answer, Change, Mode, NewToken, Problem, SettingsRequest, TakenBack};

/// What the settings are called where a file would have its name.
pub(super) const DOCUMENT: &str = "device.toml";
/// The access token, as a change names it.
const TOKEN: &str = r#"["control","token"]"#;

/// Answers `request` for the chip `model` at `endpoint`.
///
/// # Errors
///
/// The chip does not answer, keeps no settings, or refuses the save.
pub(super) fn perform(
    request: &SettingsRequest,
    scope: &SettingsScope,
    endpoint: &str,
    model: &str,
) -> Result<Answer, String> {
    let stored = chip::read(endpoint, &request.host)?;
    let read = revision(&stored);
    let mut document = Document::of_chip(stored.values.clone());
    let answer = |document: &Document, stored: &ChipSettings, revision: &Revision| Answer {
        asks: (!stored.stopped)
            .then(|| question(endpoint, model, &stored.values, &document.values)),
        ..show(scope, std::slice::from_ref(document), revision)
    };
    if request.mode == Mode::Open {
        return Ok(answer(&document, &stored, &read));
    }
    let seen = Revision::named(request.revision.as_deref());
    let moved = seen.moved(&read, &request.changes);
    if !moved.is_empty() {
        let mut taken_back = TakenBack::of(&moved);
        if moved.values().any(|why| *why == Moved::Document) {
            texts::ANOTHER_ANSWERS.clone_into(&mut taken_back.text);
        }
        return Ok(Answer {
            taken_back: Some(taken_back),
            ..answer(&document, &stored, &read)
        });
    }
    if request.mode == Mode::Save && seen != read {
        return Ok(Answer {
            problems: vec![Problem {
                document: String::new(),
                id: None,
                text: texts::CHANGED_MEANWHILE.to_owned(),
            }],
            ..answer(&document, &stored, &read)
        });
    }
    let changes: Vec<&Change> = request.changes.iter().collect();
    let refused = match document.apply(&changes) {
        Ok(()) => refused(endpoint, &document, &stored, &changes),
        Err(problem) => Some((problem, true)),
    };
    if let Some((mut problem, names_a_key)) = refused {
        let mut shown = answer(&document, &stored, &read);
        if names_a_key {
            problem.name_it(&shown.sections);
        }
        shown.problems.push(problem);
        return Ok(shown);
    }
    // Whoever asks for the save, a program stops only after the user said yes.
    if request.mode != Mode::Save || !(request.confirmed || stored.stopped) {
        return Ok(answer(&document, &stored, &read));
    }
    // A chip that restarts answers nobody for a moment, so this is what it was given.
    let saved = chip::save(endpoint, &request.host, &document.values, &stored)?;
    let new_token = changes
        .iter()
        .any(|change| change.id == TOKEN && change.op == "set")
        .then(|| NewToken {
            endpoint: endpoint.to_owned(),
            id: TOKEN.to_owned(),
        });
    let revision = revision(&saved);
    let next = scope.next.iter().filter(|_| saved.stopped).cloned();
    Ok(Answer {
        saved: true,
        next: next.collect(),
        new_token,
        ..answer(&Document::of_chip(saved.values.clone()), &saved, &revision)
    })
}

/// What the chip would refuse of the edited settings, at the setting that the reason is about, and
/// whether the reason names it by its key.
fn refused(
    endpoint: &str,
    document: &Document,
    stored: &ChipSettings,
    changes: &[&Change],
) -> Option<(Problem, bool)> {
    let refusal = chip::check(endpoint, &document.values, stored).err()?;
    let (about, text, names_a_key) = match &refusal {
        Refusal::Reader(reason) => (reason.as_str(), words::reason(reason), true),
        Refusal::Credential(setting, text) => (*setting, text.clone(), false),
    };
    let rows = document.rows();
    let named = rows
        .iter()
        .filter(|row| about.starts_with(row.key.as_str()))
        .max_by_key(|row| row.key.len());
    let only = match changes {
        [change] => Some(change.id.clone()),
        _ => None,
    };
    let problem = Problem {
        document: DOCUMENT.to_owned(),
        id: named.map(|row| row.id.clone()).or(only),
        text,
    };
    Some((problem, names_a_key))
}

/// The question before the chip restarts, with a warning when the network changes that carries the
/// connection to it.
fn question(endpoint: &str, model: &str, stored: &Value, edited: &Value) -> Confirm {
    let differs = |part: &str| stored.get(part) != edited.get(part);
    let over_its_network = !endpoint.starts_with("serial://");
    let mut text = texts::restart_question(model);
    if over_its_network && (differs("network") || differs("control")) {
        text = format!("{text} {}", texts::NETWORK_WARNING);
    }
    Confirm {
        text,
        confirm: texts::SAVE_AND_RESTART.to_owned(),
        cancel: CANCEL.to_owned(),
    }
}

/// Identifies what a user's changes were made on: the chip, its settings by their number and as they are
/// shown, and whether a save stops a program.
fn revision(stored: &ChipSettings) -> Revision {
    let chip = format!("{:?}", stored.runtime_id);
    let text = format!("{}{:?}{}", stored.stopped, stored.sequence, stored.values);
    let mut revision = Revision::default();
    revision.add(DOCUMENT, chip.as_bytes(), text.as_bytes(), &stored.values);
    revision
}

#[cfg(test)]
#[path = "chip_tests.rs"]
mod tests;
