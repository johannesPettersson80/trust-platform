//! The computers that the user puts on the canvas (specification 25 §5.2): put there, changed, taken
//! off again, and truST installed on them. The project remembers them; nothing on the computer itself
//! changes but by the installation.

use std::path::Path;

use serde_json::Value;
use trust_runtime::computer_install::target::{check_runtime_name, SshTarget};
use trust_runtime::discovery::interface_addresses;
use trust_runtime::search::project_choices::{self, Computer};

use super::{effects, payload_text, typed};
use crate::address;
use crate::request::ActRequest;
use crate::texts::computers as texts;
use crate::texts::forms as form_texts;
use crate::topology;
use crate::view::computers::kept_id;
use crate::view::runtimes;
use crate::view::types::{ActReply, HostEffect, ItemId, Refresh, Tone};

/// `computer.save`: the computer of the payload gets the typed address and name, and keeps its runtimes.
#[must_use]
pub(crate) fn save(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(project) = request.project.as_deref() else {
        return super::error(&pane, texts::NO_PROJECT);
    };
    let mut computer = match Computer::at(&said(request, "address").unwrap_or_default()) {
        Ok(computer) => computer,
        Err(reason) => return super::field_error(&pane, "address", &reason),
    };
    computer.name = said(request, "name").unwrap_or_default();
    if is_this_computer(&computer) {
        return super::field_error(&pane, "address", texts::THAT_IS_THIS_COMPUTER);
    }
    let mut computers = match project_choices::computers(project) {
        Ok(computers) => computers,
        Err(reason) => return super::error(&pane, &reason),
    };
    let earlier = payload_text(&request.op.payload, "computer");
    let Some(changed) = computers
        .iter()
        .position(|kept| Some(&kept.address) == earlier.as_ref())
    else {
        return super::error(&pane, texts::NOT_ON_THE_CANVAS);
    };
    let same = computers.iter().position(|kept| kept.is_same(&computer));
    if let Some(same) = same.filter(|same| *same != changed) {
        let there = texts::shown_already(&topology::computer_title(&computers[same]));
        return super::field_error(&pane, "address", &there);
    }
    let item = kept_id(&computer.address);
    computer.runtimes = std::mem::take(&mut computers[changed].runtimes);
    computers[changed] = computer;
    match project_choices::save_computers(project, &computers) {
        Ok(()) => {
            // `Undo` stands beside it.
            let notice = super::notice(Tone::Ok, &pane, form_texts::done(form_texts::SAVED, None));
            let select = vec![effects::select(item)];
            super::reply(true, Some(notice), select, true, Refresh::Now)
        }
        Err(reason) => super::error(&pane, &reason),
    }
}

/// `computer.remove`: the computer goes off the canvas, with the runtimes that the payload names.
#[must_use]
pub(crate) fn remove(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let payload = &request.op.payload;
    let Some(address) = payload_text(payload, "computer") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    let mut name = topology::computer_title(&Computer {
        address: address.clone(),
        ..Computer::default()
    });
    if let Some(project) = request.project.as_deref() {
        let without = project_choices::computers(project).and_then(|mut computers| {
            if let Some(own) = computers.iter().position(|kept| kept.address == address) {
                name = topology::computer_title(&computers.remove(own));
            }
            project_choices::save_computers(project, &computers)
        });
        if let Err(reason) = without {
            return super::error(&pane, &reason);
        }
    }
    let known = &request.host.settings.additional_endpoints;
    let rest: Vec<String> = known
        .iter()
        .filter(|known| !endpoints(payload).any(|own| own == known.as_str()))
        .cloned()
        .collect();
    let effects = if rest.len() == known.len() {
        Vec::new()
    } else {
        vec![effects::write_fleet_endpoints(&rest)]
    };
    let notice = super::notice(Tone::Ok, &pane, texts::removed(&name));
    super::reply(true, Some(notice), effects, true, Refresh::Now)
}

/// Whether removing the computer also changes the settings, which `Undo` cannot put back.
pub(super) fn takes_runtimes(request: &ActRequest) -> bool {
    endpoints(&request.op.payload).next().is_some()
}

fn endpoints(payload: &Value) -> impl Iterator<Item = &str> {
    let list = payload.get("endpoints").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_str)
}

/// `computer.install`: installs truST on the computer that the payload names, as the user who is
/// typed. The extension asks for the password; it never comes through here.
#[must_use]
pub(crate) fn install(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(computer) = payload_text(&request.op.payload, "computer") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    let place = address::for_ssh(&computer);
    let ssh = format!("{}@{place}", said(request, "user").unwrap_or_default());
    if SshTarget::parse(&ssh).is_err() {
        return super::field_error(&pane, "user", texts::USER_WRONG);
    }
    let name = said(request, "name").unwrap_or_default();
    if check_runtime_name(&name).is_err() {
        return super::field_error(&pane, "name", texts::RUNTIME_NAME_WRONG);
    }
    // Its card shows how far the installation is, and what went wrong.
    let computer = match keep(request, &computer) {
        Ok(computer) => computer,
        Err(reason) => return super::error(&pane, &reason),
    };
    let item = kept_id(&computer);
    let effects = vec![
        HostEffect::InstallComputer {
            computer,
            ssh,
            name,
        },
        effects::select(item),
    ];
    super::reply(true, None, effects, true, Refresh::Now)
}

/// Puts the computer at `address` on the project's canvas unless it is there, under the name that it was
/// found with; its address as the canvas knows it.
fn keep(request: &ActRequest, address: &str) -> Result<String, String> {
    let project = request.project.as_deref().ok_or(texts::NO_PROJECT)?;
    let mut computer = Computer::at(address)?;
    let mut computers = project_choices::computers(project)?;
    if let Some(kept) = computers.iter().find(|kept| kept.is_same(&computer)) {
        return Ok(kept.address.clone());
    }
    computer.name = payload_text(&request.op.payload, "label").unwrap_or_default();
    let address = computer.address.clone();
    computers.push(computer);
    project_choices::save_computers(project, &computers)?;
    Ok(address)
}

/// `computer.installed`: the runtime that an installation made joins the canvas on its computer. A chip
/// is its own computer, and gets the name that the user gave it; what did not go as the user wanted is
/// said once.
#[must_use]
pub(crate) fn installed(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let Some(endpoint) = payload_text(&request.op.payload, "endpoint") else {
        return super::error(&pane, form_texts::NO_RUNTIME);
    };
    if let Err(reason) = keep_runtime(request, &endpoint) {
        return super::error(&pane, &reason);
    }
    let known = &request.host.settings.additional_endpoints;
    let mut effects = Vec::new();
    if !known.contains(&endpoint) {
        let all: Vec<String> = known.iter().cloned().chain([endpoint.clone()]).collect();
        effects.push(effects::write_fleet_endpoints(&all));
    }
    if let Some(label) = payload_text(&request.op.payload, "label") {
        effects.push(effects::store_label(&endpoint, &label));
    }
    let item = ItemId(topology::settled_id(&runtimes::endpoint_key(&endpoint)));
    let note = payload_text(&request.op.payload, "note").map(|note| {
        let pane = format!("inspector:{}", item.as_str());
        super::notice(Tone::Warning, &pane, note)
    });
    effects.push(effects::select(item));
    super::reply(true, note, effects, true, Refresh::Now)
}

/// `computer.adopt`: the computers that truST 0.47 kept in the editor move into the project, which
/// remembers them since. An entry that names no computer, or one that the project has, is left out.
#[must_use]
pub(crate) fn adopt(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    // They are forgotten in the editor once this succeeded, so no project is a failure.
    let project = request.project.as_deref();
    let Some(project) = project.filter(|project| !project.as_os_str().is_empty()) else {
        return super::error(&pane, texts::NO_PROJECT);
    };
    let mut computers = match project_choices::computers(project) {
        Ok(computers) => computers,
        Err(reason) => return super::error(&pane, &reason),
    };
    let known = computers.len();
    let rows = request
        .op
        .payload
        .get("computers")
        .and_then(Value::as_array);
    for row in rows.into_iter().flatten() {
        let ssh = payload_text(row, "ssh").unwrap_or_default();
        let Ok(mut computer) = Computer::at(&ssh) else {
            continue;
        };
        if computers.iter().any(|kept| kept.is_same(&computer)) {
            continue;
        }
        // Without a name of its own it was called by the address that the user typed.
        computer.name = payload_text(row, "name")
            .filter(|name| !Computer::at(name).is_ok_and(|typed| typed.is_same(&computer)))
            .unwrap_or_default();
        computer.runtimes = endpoints(row)
            .filter(|&endpoint| !says_where(endpoint, &computer))
            .map(str::to_owned)
            .collect();
        computers.push(computer);
    }
    if computers.len() > known
        && let Err(reason) = project_choices::save_computers(project, &computers)
    {
        return super::error(&pane, &reason);
    }
    super::reply(true, None, Vec::new(), false, Refresh::Now)
}

/// Whether the address in `endpoint` is the computer's own, so nothing else has to say where the
/// runtime runs.
fn says_where(endpoint: &str, computer: &Computer) -> bool {
    address::endpoint_host(endpoint).is_some_and(|host| computer.is_at(&host))
}

/// Remembers that the runtime at `endpoint` runs on the computer that the payload names, when the
/// endpoint does not say so itself, as a forwarded port does not.
pub(super) fn keep_runtime(request: &ActRequest, endpoint: &str) -> Result<(), String> {
    let (Some(address), Some(project)) = (
        payload_text(&request.op.payload, "computer"),
        request.project.as_deref(),
    ) else {
        return Ok(());
    };
    let computer = Computer::at(&address)?;
    if says_where(endpoint, &computer) {
        return Ok(());
    }
    let mut computers = project_choices::computers(project)?;
    for kept in &mut computers {
        kept.runtimes.retain(|known| known != endpoint);
    }
    let own = computers.iter().position(|kept| kept.is_same(&computer));
    let own = own.unwrap_or_else(|| {
        computers.push(computer);
        computers.len() - 1
    });
    computers[own].runtimes.push(endpoint.to_owned());
    project_choices::save_computers(project, &computers)
}

/// The computer at `address`: as the project keeps it, else with its address alone.
pub(super) fn known(project: Option<&Path>, address: &str) -> Computer {
    project
        .and_then(|project| project_choices::computers(project).ok())
        .and_then(|computers| computers.into_iter().find(|kept| kept.address == address))
        .unwrap_or_else(|| Computer {
            address: address.to_owned(),
            ..Computer::default()
        })
}

/// Forgets on which computer the runtime at `endpoint` runs, as it goes off the canvas.
pub(super) fn forget_runtime(project: &Path, endpoint: &str) -> Result<(), String> {
    let mut computers = project_choices::computers(project)?;
    for kept in &mut computers {
        kept.runtimes.retain(|known| known != endpoint);
    }
    project_choices::save_computers(project, &computers)
}

/// Whether the address is one of the computer that the user sits at.
pub(super) fn is_this_computer(computer: &Computer) -> bool {
    address::is_loopback(computer.host())
        || interface_addresses()
            .iter()
            .any(|own| computer.is_at(&own.to_string()))
}

/// What the form or, for a find, the action says under `key`.
fn said(request: &ActRequest, key: &str) -> Option<String> {
    typed(request, key).or_else(|| payload_text(&request.op.payload, key))
}
