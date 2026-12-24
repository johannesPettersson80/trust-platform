//! What can be added on the canvas (specification 25 §5.2): a device to a runtime, by the last row of its
//! card, and a runtime to a computer, in the head of its frame. The rest is in the window of `Add`.

use serde_json::json;
use trust_runtime::search::project_choices::Computer;

use super::types::{Action, Confirm, Emphasis, ItemId, Op, Pane, Slot, UiOp};
use crate::panes::forms::{self, DeviceAt, FormRequest, RuntimeSetup};
use crate::texts::computers as texts;
use crate::texts::forms as form_texts;

/// The plus on the card of the runtime `id`. While it can get no device it says `why`.
pub(crate) fn of_runtime(id: &ItemId, name: &str, why: Option<&str>) -> Slot {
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
        actions: vec![Action {
            enabled: why.is_none(),
            reason: why.map(str::to_owned),
            ..action("add_connection", texts::DEVICE, open)
        }],
        label,
    }
}

/// Where a computer is that gets one more runtime.
pub(crate) enum Site<'a> {
    /// The one that the user sits at.
    Here,
    /// One that is reached at `address` and runs `system`, as far as its runtime says it.
    There { address: &'a str, system: &'a str },
    /// One whose address nobody knows.
    Unknown,
}

/// `Add runtime` of a computer: on this one it asks for the name, on another one truST looks what is there, and
/// where nobody knows the address it asks for that. While it cannot add one it says `why`.
pub(crate) fn add_runtime(site: &Site<'_>, why: Option<&str>) -> Action {
    let op = match site {
        Site::Here => forms::runtime_here(),
        Site::There { address, system } => DeviceAt {
            // The port of an address is the one of its SSH server.
            endpoint: Computer::at(address).map_or_else(
                |_| (*address).to_owned(),
                |computer| computer.host().to_owned(),
            ),
            label: None,
            computer: Some((*address).to_owned()),
            system: Some((*system).to_owned()).filter(|system| !system.is_empty()),
        }
        .add(),
        Site::Unknown => forms::opened(&DeviceAt::default().form()),
    };
    Action {
        enabled: why.is_none(),
        reason: why.map(str::to_owned),
        ..action("add_runtime", texts::ADD_RUNTIME, op)
    }
}

/// What the panel of the computer `id` at `address` offers beside its runtimes: `Settings` when the user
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
            "settings",
            texts::SETTINGS,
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
