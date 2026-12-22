//! The simulated plants on the canvas (specification 47 §5): each is a card on a line of its
//! runtime, as a device is, with a panel that says how it is, what it takes and what it gives. What a
//! runtime says of its plants comes first; while it does not run, the project's file speaks.

use serde_json::json;

use super::connections::row;
use super::list;
use super::types::{
    Action, Computer, Confirm, Connection, Emphasis, HostEffect, HoverCard, Inspector, ItemId,
    Look, Mark, Op, Pane, Pill, Problem, Row, Runtime, Section, Tone, UiOp,
};
use crate::gather::Plants;
use crate::plants::{self, Plant, ProjectPlants};
use crate::texts::forms as form_texts;
use crate::texts::graph;
use crate::texts::plants as texts;
use crate::texts::{connections as connection_texts, spoken};

/// Gives every runtime card of `computers` its plants.
pub(super) fn fill(computers: &mut [Computer], plants: &Plants) {
    for card in computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        let Some(shown) = shown(card, plants) else {
            continue;
        };
        let drawn: Vec<Connection> = shown
            .plants
            .iter()
            .map(|plant| connection(card, shown, plant))
            .collect();
        card.connections.extend(drawn);
    }
}

/// The plants of `card`: what its runtime says of them, else those of its project. A runtime that
/// runs a copy of the project has the plants of the copy, which only it knows.
fn shown<'a>(card: &Runtime, plants: &'a Plants) -> Option<&'a ProjectPlants> {
    let endpoint = card.control_endpoint.as_deref();
    let live = endpoint.and_then(|endpoint| plants.live.get(endpoint.trim()));
    let saved = || {
        let folder = card.folder.as_ref().filter(|_| !card.runs_copy)?;
        plants.saved.get(folder)?.as_ref().ok()
    };
    live.or_else(saved)
}

fn connection(card: &Runtime, project: &ProjectPlants, plant: &Plant) -> Connection {
    let id = plants::item(&card.id, &plant.id);
    let state = state(plant);
    let model = plants::model_name(&plant.model);
    let problem = problem(card, plant, &id);
    let detail = problem
        .as_ref()
        .map(|problem| problem.title.clone())
        .or_else(|| texts::about(&state.word, &spoken(&card.name)));
    let facts = rows(plant, &model);
    let values = values(plant);
    let running = state.live;
    Connection {
        list: list::cells(
            "connection",
            [
                (list::KIND, Some(texts::PLANT)),
                (list::NAME, Some(plant.display_name.as_str())),
                (list::STATE, Some(state.word.as_str())),
                (list::ADDRESS, None),
                (list::TYPE, Some(model.as_str())),
                (list::BELONGS_TO, Some(card.name.as_str())),
                (list::DETAIL, detail.as_deref()),
                (list::VALUES, values.as_deref()),
                (list::LAST_SEEN, None),
                (list::RESPONSE_TIME, None),
            ],
        ),
        hover: HoverCard {
            title: plant.display_name.clone(),
            rows: facts.clone(),
        },
        inspector: Inspector {
            breadcrumb: graph::breadcrumb(texts::PLANT),
            kind: texts::PLANT.to_owned(),
            title: plant.display_name.clone(),
            health: Some(state.clone()),
            about: texts::about(&state.word, &spoken(&card.name)),
            problem,
            tiles: Vec::new(),
            primary: vec![settings(card, plant, &id)],
            secondary: vec![
                control_studio(card, project, plant),
                remove(card, plant, &id),
            ],
            sections: vec![Section {
                heading: None,
                rows: facts,
            }],
            edit: None,
            settings: false,
            activity: false,
        },
        protocol: plants::PROTOCOL.to_owned(),
        protocol_name: texts::PLANT.to_owned(),
        params: Some(json!({ "plant": plant.id })),
        link: None,
        name: plant.display_name.clone(),
        address: Some(model),
        detail,
        dot: state.tone,
        live: running,
        role_word: connection_texts::role_simulation(),
        marks: if plant.enabled {
            Vec::new()
        } else {
            vec![Mark::Disabled]
        },
        look: Look::Normal,
        wire_port: true,
        subdevices: Vec::new(),
        dimmed: false,
        hidden: false,
        id,
        state,
    }
}

/// How the plant is, by the state that matters most.
fn state(plant: &Plant) -> Pill {
    let word = plant
        .states
        .first()
        .map_or(texts::UNAVAILABLE, String::as_str);
    let tone = match word {
        texts::RUNNING => Tone::Ok,
        texts::RESTART_REQUIRED => Tone::Warning,
        texts::FAULTED => Tone::Error,
        _ => Tone::Neutral,
    };
    Pill {
        word: word.to_owned(),
        tone,
        live: tone == Tone::Ok,
    }
}

/// What is wrong with the plant, and what helps.
fn problem(card: &Runtime, plant: &Plant, id: &ItemId) -> Option<Problem> {
    let restart = card
        .inspector
        .secondary
        .iter()
        .find(|action| action.id == "restart" && action.enabled)
        .cloned();
    let (tone, title, text, fix) = match plant.states.first()?.as_str() {
        texts::FAULTED => (
            Tone::Error,
            texts::FAULT,
            texts::FAULT_CHECK.to_owned(),
            [Some(settings(card, plant, id)), restart],
        ),
        texts::RESTART_REQUIRED => (
            Tone::Warning,
            texts::OLD_SETTINGS,
            texts::restart(&spoken(&card.name)),
            [restart, None],
        ),
        _ => return None,
    };
    Some(Problem {
        tone,
        title: title.to_owned(),
        text: Some(text),
        fix: fix.into_iter().flatten().collect(),
    })
}

/// The facts of a plant: its model, what it takes and gives now, and which settings run.
fn rows(plant: &Plant, model: &str) -> Vec<Row> {
    let live = plant.live_sample.as_ref();
    let values = |addresses: &[String], values: Option<&Vec<f64>>| {
        let lines: Vec<String> = addresses
            .iter()
            .enumerate()
            .map(|(at, address)| {
                texts::with_value(address, values.and_then(|values| values.get(at)).copied())
            })
            .collect();
        if lines.is_empty() {
            connection_texts::NONE.to_owned()
        } else {
            lines.join("\n")
        }
    };
    let mut rows = vec![
        row(texts::ROW_MODEL, model),
        row(
            texts::ROW_COMMAND,
            values(&plant.command_sources, live.map(|live| &live.command)),
        ),
        row(
            texts::ROW_FEEDBACK,
            values(&plant.feedback_targets, live.map(|live| &live.feedback)),
        ),
    ];
    if plant.states.len() > 1 {
        rows.push(row(texts::ROW_ALSO, plant.states[1..].join(", ")));
    }
    rows.push(row(texts::ROW_ID, plant.id.as_str()));
    let settings = |revision: &Option<String>| {
        revision
            .as_deref()
            .map_or_else(|| texts::NONE_REPORTED.to_owned(), short)
    };
    rows.push(row(
        texts::ROW_SAVED,
        settings(&plant.saved_configuration_revision),
    ));
    rows.push(row(
        texts::ROW_RUNNING,
        settings(&plant.active_configuration_revision),
    ));
    rows
}

/// A state of the file as a person compares it: the first twelve digits of its sum.
fn short(revision: &str) -> String {
    let sum = revision.rsplit(':').next().unwrap_or(revision);
    sum.chars().take(12).collect()
}

/// What a running plant takes and gives, for its row of the list.
fn values(plant: &Plant) -> Option<String> {
    let sample = plant.live_sample.as_ref()?;
    let list = |values: &[f64]| {
        values
            .iter()
            .map(|value| texts::number(*value))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(format!(
        "{} → {}",
        list(&sample.command),
        list(&sample.feedback)
    ))
}

fn action(id: &str, label: &str, emphasis: Emphasis, reason: Option<&str>, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: reason.is_none(),
        reason: reason.map(str::to_owned),
        emphasis,
        confirm: None,
        op,
    }
}

/// Opens the setup window of the plant.
fn settings(card: &Runtime, plant: &Plant, id: &ItemId) -> Action {
    let reason = if card.folder.is_none() {
        Some(texts::PROJECT_ELSEWHERE)
    } else if plant.configuration.is_none() {
        Some(texts::NOT_EDITABLE)
    } else {
        None
    };
    action(
        "settings",
        texts::SETTINGS,
        Emphasis::Primary,
        reason,
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Plant {
                    runtime: card.id.clone(),
                    plant: Some(id.clone()),
                },
            },
        },
    )
}

/// Opens the plant in Control Studio, with the settings that it is compared with there.
fn control_studio(card: &Runtime, project: &ProjectPlants, plant: &Plant) -> Action {
    let saved = plant.saved_configuration_revision.clone();
    action(
        "control_studio",
        texts::CONTROL_STUDIO,
        Emphasis::Secondary,
        saved.is_none().then_some(texts::SAVE_FIRST),
        Op::Host {
            effect: HostEffect::OpenControlStudio {
                project_id: project.project_id.clone(),
                runtime_id: card.id.clone(),
                plant_id: plant.id.clone(),
                saved_configuration_revision: saved.unwrap_or_default(),
                active_configuration_digest: plant.active_configuration_revision.clone(),
            },
        },
    )
}

/// Takes the plant out of the project.
fn remove(card: &Runtime, plant: &Plant, id: &ItemId) -> Action {
    Action {
        confirm: Some(Confirm {
            text: texts::confirm_remove(&plant.display_name),
            confirm: connection_texts::REMOVE.to_owned(),
            cancel: form_texts::CANCEL.to_owned(),
        }),
        ..action(
            "remove",
            connection_texts::REMOVE_CONNECTION,
            Emphasis::Danger,
            card.folder
                .is_none()
                .then_some(texts::PROJECT_ELSEWHERE),
            Op::Rust {
                action: "plant.remove".to_owned(),
                payload: json!({ "runtime": card.id, "connection": id }),
            },
        )
    }
}
