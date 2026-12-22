//! The free places of the canvas (specification 25 §5.2): on a computer beside its runtimes, under
//! the devices of a runtime, and after the last computer. Each offers what can be added there and
//! nothing else.

use serde_json::json;

use super::types::{Action, Confirm, EditSwitch, Emphasis, ItemId, Op, Pane, Slot, UiOp};
use crate::panes::add;
use crate::panes::forms::{self, FormRequest, RuntimeSetup};
use crate::texts::computers as texts;
use crate::texts::forms as form_texts;
use crate::texts::found as found_texts;

/// The place under the devices of the runtime `id`.
pub(crate) fn of_runtime(id: &ItemId, name: &str) -> Slot {
    let label = texts::connect_a_device(name);
    let open = Op::Ui {
        ui: UiOp::Open {
            pane: Pane::Add {
                runtime: Some(id.clone()),
            },
        },
    };
    Slot {
        word: texts::DEVICE.to_owned(),
        actions: vec![action("add_connection", &label, open)],
        label,
    }
}

/// The place on the computer that the user sits at.
pub(crate) fn here() -> Slot {
    Slot {
        label: texts::ADD_RUNTIME_HERE.to_owned(),
        word: texts::RUNTIME.to_owned(),
        actions: vec![action(
            "add_runtime",
            form_texts::RUN_LOCAL_RUNTIME,
            forms::setup(RuntimeSetup::Local),
        )],
    }
}

/// The place on the computer `name`, which is reached at `address`.
pub(crate) fn elsewhere(name: &str, address: &str) -> Slot {
    let form = |setup: RuntimeSetup| {
        forms::opened(&FormRequest {
            setup: Some(setup),
            computer: Some(address.to_owned()),
            ..FormRequest::default()
        })
    };
    Slot {
        label: texts::add_runtime(name),
        word: texts::RUNTIME.to_owned(),
        actions: vec![
            action("install", texts::INSTALL_TRUST, form(RuntimeSetup::Install)),
            action(
                "connect_runtime",
                found_texts::IT_RUNS_TRUST,
                form(RuntimeSetup::Connect),
            ),
        ],
    }
}

/// The place after the last computer: what `+ Add` lists under `Runtimes`, without the one more
/// runtime on this computer, which has a place there.
pub(crate) fn after_the_last() -> Slot {
    Slot {
        label: texts::ADD_COMPUTER.to_owned(),
        word: texts::COMPUTER_OR_CHIP.to_owned(),
        actions: add::runtime_entries()
            .into_iter()
            .filter(|entry| entry.protocol != add::LOCAL_RUNTIME)
            .map(|entry| entry.action)
            .collect(),
    }
}

/// The switch that shows the places.
pub(crate) fn switch() -> EditSwitch {
    EditSwitch {
        edit: texts::EDIT_CANVAS.to_owned(),
        done: texts::DONE.to_owned(),
        help: texts::EDIT_CANVAS_HELP.to_owned(),
    }
}

/// What the panel of the computer `id` at `address` offers beside its place: `Edit` when the user
/// `kept` it, and `Remove`, which also takes the runtimes at the `added` endpoints off the canvas.
pub(crate) fn of_computer(
    id: &ItemId,
    name: &str,
    address: &str,
    kept: bool,
    added: &[&str],
) -> Vec<Action> {
    let mut actions = Vec::new();
    if kept {
        actions.push(action(
            "edit",
            texts::EDIT,
            forms::opened(&FormRequest {
                setup: Some(RuntimeSetup::Computer),
                computer: Some(address.to_owned()),
                ..FormRequest::default()
            }),
        ));
    }
    if kept || !added.is_empty() {
        let mut remove = action(
            "remove",
            texts::REMOVE,
            Op::Rust {
                action: "computer.remove".to_owned(),
                payload: json!({
                    "pane": format!("inspector:{}", id.as_str()),
                    "computer": address,
                    "endpoints": added,
                }),
            },
        );
        if !added.is_empty() {
            remove.confirm = Some(Confirm {
                text: texts::remove_question(name, added.len()),
                confirm: texts::REMOVE.to_owned(),
                cancel: form_texts::CANCEL.to_owned(),
            });
        }
        actions.push(remove);
    }
    actions
}

fn action(id: &str, label: &str, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op,
    }
}
