//! What an item says when the runtime would not start with what the project's files hold for it
//! (specification 25 §5.5 and §5.9): which setting is wrong, what follows, and the way to it.

use trust_runtime::fleet_topology::FleetProblem;

use super::types::{Action, Emphasis, HostEffect, ItemId, Op, Problem, Runtime, Tone, UiOp};
use crate::panes::forms::CatalogProtocol;
use crate::texts::connections;
use crate::texts::story as texts;
use crate::words;

/// The reader's reason with the setting called as its form calls it.
pub(crate) fn reason(refusal: &str, schema: Option<&CatalogProtocol>) -> String {
    let said = words::reason(refusal);
    schema
        .into_iter()
        .flat_map(|schema| &schema.fields)
        .find_map(|field| {
            let key = format!("io.params.{}", field.id);
            words::naming(&said, &key)?;
            let label = field.label.split(" (").next().unwrap_or(&field.label);
            Some(words::with_name(&said, &key, label))
        })
        .unwrap_or(said)
}

/// The problem of the connection `item`, whose saved settings its runtime refuses.
pub(crate) fn connection(
    reason: String,
    item: &ItemId,
    runtime: &str,
    runs: Option<bool>,
) -> Problem {
    Problem {
        tone: Tone::Error,
        title: reason,
        text: Some(texts::would_not_start(runtime, runs == Some(true))),
        fix: vec![settings(item)],
    }
}

/// The problem of the server `item`, whose settings name nobody who may connect.
pub(crate) fn nobody_in(item: &ItemId) -> Problem {
    let mut settings = settings(item);
    settings.op = Op::Ui {
        ui: UiOp::Settings {
            item: item.clone(),
            find: Some(connections::FIND_CLIENTS.to_owned()),
        },
    };
    Problem {
        tone: Tone::Warning,
        title: connections::NOBODY_MAY_CONNECT.to_owned(),
        text: Some(connections::NAME_A_CLIENT.to_owned()),
        fix: vec![settings],
    }
}

/// The problem of a runtime with a mistake in a file that belongs to none of its devices.
pub(crate) fn runtime(runtime: &Runtime) -> Option<Problem> {
    let FleetProblem {
        file,
        line,
        message,
    } = runtime.problems.first()?;
    let running = runtime.state.live;
    let path = runtime
        .folder
        .as_ref()
        .map(|folder| folder.join(file).display().to_string());
    let open = path.map(|path| Action {
        id: "open_file".to_owned(),
        label: texts::open_file(file),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Host {
            effect: HostEffect::OpenDocument { path, line: *line },
        },
    });
    // The settings of a text that cannot be read cannot be shown either.
    let fix = if line.is_some() {
        open.into_iter().collect()
    } else {
        vec![settings(&runtime.id)]
    };
    Some(Problem {
        tone: Tone::Error,
        title: texts::mistake_in(file, *line),
        text: Some(format!(
            "{} {}",
            words::reason(message),
            texts::would_not_start(&runtime.name, running)
        )),
        fix,
    })
}

fn settings(item: &ItemId) -> Action {
    Action {
        id: "settings".to_owned(),
        label: connections::SETTINGS.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui {
            ui: UiOp::Settings {
                item: item.clone(),
                find: None,
            },
        },
    }
}
