//! The add window (specification 25 §5.2 and §5.14): what `Add` offers. Its catalog comes from the
//! runtime that it adds to when that one served it, and else from the tool's own.
//!
//! - The target: the runtime whose card opened the window, else the selected one, else the Simulator,
//!   else the first runtime shown.
//! - `Controller` first, with one entry: a runtime is a runtime wherever it runs, and its form asks
//!   where.
//! - The catalog's groups in their canonical order, without the empty ones. A protocol that the tool
//!   knows and gives no entry is a setting; one that it does not know goes last into `Other`.
//! - Every kind is on offer at every runtime. The form of one that does not work there says why, and what
//!   to do instead.

use std::collections::BTreeSet;

use super::forms::{self, Catalog, CatalogProtocol, FormRequest, RuntimeSetup};
use crate::gather::Gathered;
use crate::inputs::Facts;
use crate::plants;
use crate::request::ViewRequest;
use crate::texts::forms as texts;
use crate::texts::graph;
use crate::texts::plants as plant_texts;
use crate::topology::{self, RuntimeOrigin, Topology};
use crate::view::lifecycle::Owner;
use crate::view::runtimes;
use crate::view::states;
use crate::view::types::{
    Action, AddDialog, AddEntry, AddGroup, Emphasis, HostEffect, ItemId, Op, RuntimeRef,
};

/// A runtime that the window can add to.
pub(crate) struct Candidate<'a> {
    /// Its identity and its name as its card shows it.
    pub(crate) reference: RuntimeRef,
    /// The runtime.
    runtime: &'a topology::Runtime,
    /// Whether it is the simulator.
    simulator: bool,
}

/// The add window of the view, for the runtime that `request` names or selects.
pub(crate) fn add_dialog(
    topology: &Topology,
    facts: &Facts,
    gathered: &Gathered,
    request: &ViewRequest,
) -> AddDialog {
    let candidates = candidates(topology, facts);
    let chosen = request.view.adding_to.as_deref();
    let target = add_target(&candidates, chosen.or(request.view.selected.as_deref()));
    let mut dialog = crate::view::empty_add_dialog();
    dialog.runtimes.entries = vec![runtime_entry()];
    let Some(target) = target else {
        dialog.catalog_state = Some(texts::ADD_A_RUNTIME_FIRST.to_owned());
        return dialog;
    };
    let endpoint = target.runtime.control_endpoint.as_deref();
    let Some(catalog) = Catalog::for_runtime(gathered, endpoint) else {
        dialog.catalog_state = Some(texts::CATALOG_UNAVAILABLE.to_owned());
        return dialog;
    };
    let serving = serving(&candidates, target);
    dialog.groups = groups(&catalog, &target.reference, &serving.reference);
    if dialog.groups.is_empty() {
        dialog.catalog_state = Some(texts::CATALOG_UNAVAILABLE.to_owned());
    }
    let group = |dialog: &mut AddDialog, id: &str| {
        let label = &catalog.groups.iter().find(|group| group.id == id)?.label;
        dialog.groups.iter().position(|group| group.label == *label)
    };
    if let Some(devices) = group(&mut dialog, DEVICES) {
        dialog.groups[devices].entries.push(own_protocol());
    }
    if let Some(without_hardware) = group(&mut dialog, WITHOUT_HARDWARE) {
        let plant = simulated_plant(target, facts);
        dialog.groups[without_hardware].entries.insert(0, plant);
    }
    dialog
}

/// The catalog's groups that get an entry of the tool itself.
const DEVICES: &str = "devices";
const WITHOUT_HARDWARE: &str = "without_hardware";

/// Every runtime that can get a device, in the order of the computers' cards: all but those that only another
/// one or an announcement speaks of, which nobody has connected yet.
pub(crate) fn candidates<'a>(topology: &'a Topology, facts: &Facts) -> Vec<Candidate<'a>> {
    topology
        .hosts
        .iter()
        .flat_map(topology::Host::all_runtimes)
        .filter(|runtime| runtime.origin != RuntimeOrigin::Discovered)
        .map(|runtime| {
            let owner = runtimes::owner(runtime, facts);
            Candidate {
                reference: RuntimeRef {
                    id: ItemId(runtime.id.clone()),
                    name: runtimes::name(runtime, facts),
                },
                runtime,
                simulator: owner == Owner::Simulator,
            }
        })
        .collect()
}

/// The runtime that the window adds to: the `chosen` one, else the simulator, else the first.
pub(crate) fn add_target<'c, 'a>(
    candidates: &'c [Candidate<'a>],
    chosen: Option<&str>,
) -> Option<&'c Candidate<'a>> {
    chosen
        .and_then(|chosen| {
            candidates
                .iter()
                .find(|candidate| candidate.reference.id.as_str() == chosen)
        })
        .or_else(|| candidates.iter().find(|candidate| candidate.simulator))
        .or_else(|| candidates.first())
}

/// The runtime that a service is added to: `target`, unless it is the simulator, which serves
/// nobody, and another runtime does: the run target, else one of this computer.
fn serving<'c, 'a>(
    candidates: &'c [Candidate<'a>],
    target: &'c Candidate<'a>,
) -> &'c Candidate<'a> {
    if !target.simulator {
        return target;
    }
    let serves = || candidates.iter().filter(|candidate| !candidate.simulator);
    serves()
        .find(|candidate| candidate.runtime.run_target)
        .or_else(|| serves().find(|candidate| candidate.runtime.managed.is_some()))
        .unwrap_or(target)
}

fn enabled(id: &str, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: texts::ADD.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op,
    }
}

fn entry(id: &str, title: &str, badge: &str, purpose: &str, action: Action) -> AddEntry {
    AddEntry {
        protocol: id.to_owned(),
        title: title.to_owned(),
        badge: badge.to_owned(),
        purpose: purpose.to_owned(),
        action,
    }
}

/// The entry of one more runtime, wherever it runs.
pub(crate) fn runtime_entry() -> AddEntry {
    let id = RuntimeSetup::Runtime.form_id();
    entry(
        id,
        graph::RUNTIME_KIND,
        texts::RUNTIME_BADGE,
        texts::RUNTIME_PURPOSE,
        enabled(id, forms::setup(RuntimeSetup::Runtime)),
    )
}

/// The catalog's groups in their canonical order, each left out when empty, then `Other` with every
/// protocol that has an entry and that no group holds (specification 25 §5.14). A service goes to the runtime `serving`, all else to `target`.
pub(crate) fn groups(
    catalog: &Catalog,
    target: &RuntimeRef,
    serving: &RuntimeRef,
) -> Vec<AddGroup> {
    let on = |protocol: &CatalogProtocol| {
        if states::is_service(&protocol.id) {
            serving
        } else {
            target
        }
    };
    let mut placed = BTreeSet::new();
    let mut groups = Vec::new();
    for group in &catalog.groups {
        let entries: Vec<AddEntry> = group
            .protocols
            .iter()
            .filter_map(|id| catalog.offered(id))
            .filter_map(|protocol| {
                placed.insert(protocol.id.as_str());
                protocol_entry(protocol, on(protocol))
            })
            .collect();
        if !entries.is_empty() {
            groups.push(AddGroup {
                label: group.label.clone(),
                entries,
            });
        }
    }
    let other: Vec<AddEntry> = catalog
        .protocols
        .iter()
        .filter(|protocol| !placed.contains(protocol.id.as_str()))
        .filter_map(|protocol| protocol_entry(protocol, on(protocol)))
        .collect();
    if !other.is_empty() {
        groups.push(AddGroup {
            label: texts::OTHER_CHOICES.to_owned(),
            entries: other,
        });
    }
    groups
}

/// A protocol's entry, in the words of its picker entry; `None` for one without, which is a setting of
/// a runtime.
fn protocol_entry(protocol: &CatalogProtocol, target: &RuntimeRef) -> Option<AddEntry> {
    let picker = protocol.picker.as_ref()?;
    let op = forms::opened(&FormRequest {
        protocol: Some(protocol.id.clone()),
        runtime: Some(target.id.0.clone()),
        ..FormRequest::default()
    });
    Some(entry(
        &protocol.id,
        &picker.title,
        &picker.badge,
        &picker.purpose,
        enabled(&protocol.id, op),
    ))
}

/// What truST has no connection for: the program talks to it itself, with a TCP or UDP block
/// (specification 42 §2). The examples show how, and the canvas draws the block's connection.
fn own_protocol() -> AddEntry {
    let open = Op::Host {
        effect: HostEffect::OpenExample,
    };
    entry(
        "own_protocol",
        texts::OWN_PROTOCOL,
        texts::OWN_PROTOCOL_BADGE,
        texts::OWN_PROTOCOL_PURPOSE,
        enabled("own_protocol", open),
    )
}

/// What takes the place of the hardware that the program controls (specification 47 §3). At a runtime
/// that cannot have one its form says why.
fn simulated_plant(target: &Candidate<'_>, facts: &Facts) -> AddEntry {
    let endpoint = target.runtime.control_endpoint.as_deref();
    let folder = runtimes::folder(target.runtime, facts, endpoint);
    let copy = runtimes::owner(target.runtime, facts) == Owner::Session;
    let open = if folder.is_some() && !copy {
        plants::new_plant(&target.reference.id)
    } else {
        forms::opened(&FormRequest {
            protocol: Some(plants::PROTOCOL.to_owned()),
            runtime: Some(target.reference.id.0.clone()),
            ..FormRequest::default()
        })
    };
    entry(
        plants::PROTOCOL,
        plant_texts::PLANT,
        plant_texts::BADGE,
        plant_texts::PURPOSE,
        enabled(plants::PROTOCOL, open),
    )
}
