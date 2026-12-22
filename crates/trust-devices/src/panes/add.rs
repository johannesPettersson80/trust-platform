//! The add dialog (specification 25 §5.9 and §5.14): what `+ Add` offers for the runtime it adds
//! to. Its catalog comes from that runtime when it served one, and else from the tool's own.
//!
//! - The target: the runtime whose menu or free place opened the dialog, else the selected one, else
//!   the simulator, else the first runtime shown.
//! - `Runtimes` first: another computer, one entry per chip of truST's chip files, one more runtime
//!   on this computer, and a runtime that runs already.
//! - The catalog's groups in their canonical order, without the empty ones. `discovery` is never
//!   an entry, and a protocol that no group holds is never dropped: it goes last into the advanced
//!   `Other choices`.
//! - The quick starts, while the target has no connections yet.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

use super::forms::{self, Catalog, CatalogProtocol, FormRequest, RuntimeSetup};
use crate::gather::Gathered;
use crate::inputs::Facts;
use crate::plants;
use crate::request::ViewRequest;
use crate::texts::forms as texts;
use crate::texts::graph;
use crate::texts::plants as plant_texts;
use crate::topology::{self, RuntimeOrigin, Topology};
use crate::view::chips;
use crate::view::lifecycle::Owner;
use crate::view::runtimes;
use crate::view::states;
use crate::view::types::{
    Action, AddDialog, AddEntry, AddGroup, AdvancedToggle, Emphasis, HostEffect, ItemId, Op, Pane,
    QuickStart, RuntimeRef, UiOp,
};

/// A runtime that the dialog can add to.
pub(crate) struct Candidate<'a> {
    /// Its identity and its name as its card shows it.
    pub(crate) reference: RuntimeRef,
    /// The runtime.
    runtime: &'a topology::Runtime,
    /// Whether it is the simulator.
    simulator: bool,
}

/// The add dialog of the view, for the runtime that `request` names or selects.
pub(crate) fn add_dialog(
    topology: &Topology,
    facts: &Facts,
    gathered: &Gathered,
    request: &ViewRequest,
) -> AddDialog {
    let candidates = candidates(topology, facts);
    let chosen = request.view.adding_to.as_deref();
    let target = add_target(&candidates, chosen.or(request.view.selected.as_deref()));
    let catalog = Catalog::for_runtime(
        gathered,
        target.and_then(|target| target.runtime.control_endpoint.as_deref()),
    );
    let reference = target.map(|target| &target.reference);
    let mut dialog = crate::view::empty_add_dialog();
    dialog.target = reference.cloned();
    dialog.runtime_choices = candidates
        .iter()
        .map(|candidate| candidate.reference.clone())
        .collect();
    if let Some(folder) = &facts.project_folder
        && let Some(name) = folder.file_name()
    {
        dialog.title = graph::add_to(&name.to_string_lossy());
    }
    dialog.runtimes.entries = runtime_entries();
    let Some(catalog) = catalog else {
        dialog.catalog_state = Some(texts::CATALOG_UNAVAILABLE.to_owned());
        return dialog;
    };
    let serving = serving(&candidates, target).map(|candidate| &candidate.reference);
    dialog.groups = groups(&catalog, reference, serving);
    if dialog.groups.is_empty() {
        dialog.catalog_state = Some(texts::NO_TYPES.to_owned());
    }
    if let Some(tags) = dialog.groups.iter_mut().find(|group| {
        let clients = |entry: &AddEntry| topology::is_client(&entry.protocol);
        !group.advanced && group.entries.iter().any(clients)
    }) {
        tags.entries.push(own_protocol());
    }
    if let Some(target) = target {
        let simulation = simulation(target, facts);
        let ordinary = dialog.groups.iter().take_while(|group| !group.advanced);
        dialog.groups.insert(ordinary.count(), simulation);
    }
    dialog.advanced_toggle = advanced_toggle(&dialog.groups);
    if let Some(target) = target.filter(|target| target.runtime.endpoints.is_empty()) {
        dialog.quick_starts = quick_starts(&catalog, &target.reference);
    }
    dialog
}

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
                    name: runtimes::display_name(runtime, owner),
                },
                runtime,
                simulator: owner == Owner::Simulator,
            }
        })
        .collect()
}

/// The runtime that the dialog adds to: the `chosen` one, else the simulator, else the first.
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
    target: Option<&'c Candidate<'a>>,
) -> Option<&'c Candidate<'a>> {
    let serves = || candidates.iter().filter(|candidate| !candidate.simulator);
    target
        .filter(|target| !target.simulator)
        .or_else(|| serves().find(|candidate| candidate.runtime.run_target))
        .or_else(|| serves().find(|candidate| candidate.runtime.managed.is_some()))
        .or(target)
}

fn enabled(id: &str, label: &str, op: Op) -> Action {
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

fn entry(id: &str, title: &str, badge: &str, purpose: &str, action: Action) -> AddEntry {
    AddEntry {
        protocol: id.to_owned(),
        title: title.to_owned(),
        badge: badge.to_owned(),
        purpose: purpose.to_owned(),
        action,
    }
}

/// The entry of one more runtime on this computer.
pub(crate) const LOCAL_RUNTIME: &str = "runtime.local";

/// The entries of `Runtimes` (specification 25 §5.2 and §5.14): another computer, the chips that
/// truST's firmware can be installed on from here, one more runtime on this computer, and a runtime
/// that runs already.
pub(crate) fn runtime_entries() -> Vec<AddEntry> {
    let computer = |id: &str, title: &str, purpose: &str, op: Op| {
        entry(
            id,
            title,
            graph::KIND_COMPUTER,
            purpose,
            enabled(id, title, op),
        )
    };
    let mut entries = vec![computer(
        "computer",
        texts::ANOTHER_COMPUTER,
        texts::ANOTHER_COMPUTER_DETAIL,
        forms::setup(RuntimeSetup::Computer),
    )];
    let installable = chips::all().iter().filter(|chip| chips::installable(chip));
    entries.extend(installable.map(|chip| {
        let id = format!("chip.{}", chip.identity.name);
        entry(
            &id,
            &chip.identity.model,
            graph::KIND_CHIP,
            &chip_purpose(&chip.interfaces),
            enabled(
                &id,
                &chip.identity.model,
                forms::install_on(&chip.identity.name, None),
            ),
        )
    }));
    entries.extend([
        computer(
            LOCAL_RUNTIME,
            texts::RUN_LOCAL_RUNTIME,
            texts::RUN_LOCAL_DETAIL,
            forms::setup(RuntimeSetup::Local),
        ),
        computer(
            "runtime.connect",
            texts::CONNECT_EXISTING_RUNTIME,
            texts::CONNECT_EXISTING_DETAIL,
            forms::setup(RuntimeSetup::Connect),
        ),
    ]);
    entries
}

/// What a chip's entry offers: the truST firmware and the links it is reached over.
fn chip_purpose(interfaces: &trust_chips::Interfaces) -> String {
    let links: Vec<&str> = [
        (&interfaces.ethernet, texts::LINK_ETHERNET),
        (&interfaces.wifi, texts::LINK_WIFI),
        (&interfaces.bluetooth, texts::LINK_BLUETOOTH),
        (&interfaces.usb, texts::LINK_USB),
    ]
    .into_iter()
    .filter(|(controllers, _)| !controllers.is_empty())
    .map(|(_, link)| link)
    .collect();
    texts::chip_purpose(&links)
}

/// The catalog's groups in their canonical order, each without the protocols the catalog lacks
/// and left out when empty, then `Other choices` with every protocol that no group holds,
/// except `discovery` (specification 25 §5.9). The canvas's add picker shows the same groups.
pub(crate) fn groups(
    catalog: &Catalog,
    target: Option<&RuntimeRef>,
    serving: Option<&RuntimeRef>,
) -> Vec<AddGroup> {
    let on = |protocol: &CatalogProtocol| {
        if states::is_service(&protocol.id) {
            serving
        } else {
            target
        }
    };
    let mut placed = BTreeSet::from(["discovery"]);
    let mut groups = Vec::new();
    for group in &catalog.groups {
        let entries: Vec<AddEntry> = group
            .protocols
            .iter()
            .filter_map(|id| catalog.protocol(id))
            .map(|protocol| {
                placed.insert(protocol.id.as_str());
                protocol_entry(protocol, on(protocol))
            })
            .collect();
        if !entries.is_empty() {
            groups.push(AddGroup {
                label: group.label.clone(),
                advanced: group.advanced,
                entries,
            });
        }
    }
    let other: Vec<AddEntry> = catalog
        .protocols
        .iter()
        .filter(|protocol| !placed.contains(protocol.id.as_str()))
        .map(|protocol| protocol_entry(protocol, on(protocol)))
        .collect();
    if !other.is_empty() {
        groups.push(AddGroup {
            label: texts::OTHER_CHOICES.to_owned(),
            advanced: true,
            entries: other,
        });
    }
    groups
}

/// A protocol's entry, in the words of its picker entry; a protocol without one shows its form's
/// title and purpose and a badge made from its ID.
fn protocol_entry(protocol: &CatalogProtocol, target: Option<&RuntimeRef>) -> AddEntry {
    let (title, badge, purpose) = match &protocol.picker {
        Some(picker) => (
            picker.title.clone(),
            picker.badge.clone(),
            picker.purpose.clone(),
        ),
        None => (
            protocol.title.clone(),
            texts::fallback_badge(&protocol.id),
            protocol.purpose.clone(),
        ),
    };
    let op = forms::opened(&FormRequest {
        protocol: Some(protocol.id.clone()),
        runtime: target.map(|target| target.id.0.clone()),
        ..FormRequest::default()
    });
    AddEntry {
        protocol: protocol.id.clone(),
        action: enabled(&protocol.id, &title, op),
        title,
        badge,
        purpose,
    }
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
        enabled("own_protocol", texts::OWN_PROTOCOL, open),
    )
}

/// What takes the place of the hardware that the program controls (specification 47 §3).
fn simulation(target: &Candidate<'_>, facts: &Facts) -> AddGroup {
    let endpoint = target.runtime.control_endpoint.as_deref();
    let here = runtimes::folder(target.runtime, facts, endpoint).is_some();
    let open = Op::Ui {
        ui: UiOp::Open {
            pane: Pane::Plant {
                runtime: target.reference.id.clone(),
                plant: None,
            },
        },
    };
    AddGroup {
        label: plant_texts::GROUP.to_owned(),
        advanced: false,
        entries: vec![entry(
            plants::PROTOCOL,
            plant_texts::PLANT,
            plant_texts::BADGE,
            plant_texts::PURPOSE,
            Action {
                enabled: here,
                reason: (!here).then(|| plant_texts::PROJECT_ELSEWHERE.to_owned()),
                ..enabled(plants::PROTOCOL, plant_texts::PLANT, open)
            },
        )],
    }
}

/// The toggle of the advanced groups, with the number of their entries; none without them.
fn advanced_toggle(groups: &[AddGroup]) -> Option<AdvancedToggle> {
    let count: usize = groups
        .iter()
        .filter(|group| group.advanced)
        .map(|group| group.entries.len())
        .sum();
    (count > 0).then(|| AdvancedToggle {
        show_label: texts::SHOW_ADVANCED.to_owned(),
        hide_label: texts::HIDE_ADVANCED.to_owned(),
        count: u32::try_from(count).unwrap_or(u32::MAX),
    })
}

/// The quick starts of a runtime without connections (specification 25 §5.14), each opening its
/// protocol's form with the values its description names, for the protocols the catalog holds.
fn quick_starts(catalog: &Catalog, target: &RuntimeRef) -> Vec<QuickStart> {
    let starts = [
        (
            "simulated",
            texts::QUICK_SIMULATED,
            texts::QUICK_SIMULATED_DETAIL,
            json!({ "mode": "counter" }),
        ),
        (
            "loopback",
            texts::QUICK_LOOPBACK,
            texts::QUICK_LOOPBACK_DETAIL,
            json!({}),
        ),
        (
            "modbus_tcp",
            texts::QUICK_MODBUS,
            texts::QUICK_MODBUS_DETAIL,
            json!({ "address": "192.168.1.50:502", "unit_id": 1 }),
        ),
        (
            "mqtt",
            texts::QUICK_MQTT,
            texts::QUICK_MQTT_DETAIL,
            json!({}),
        ),
    ];
    starts
        .into_iter()
        .filter(|(protocol, ..)| catalog.protocol(protocol).is_some())
        .map(|(protocol, title, description, prefill)| {
            let prefill = match prefill {
                Value::Object(values) if !values.is_empty() => Some(values),
                _ => None::<Map<String, Value>>,
            };
            let op = forms::opened(&FormRequest {
                protocol: Some(protocol.to_owned()),
                runtime: Some(target.id.0.clone()),
                prefill,
                ..FormRequest::default()
            });
            QuickStart {
                title: title.to_owned(),
                description: description.to_owned(),
                action: enabled(&format!("quick_start.{protocol}"), title, op),
            }
        })
        .collect()
}
