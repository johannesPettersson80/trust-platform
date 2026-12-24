//! The shelf under the canvas: a card for each thing that was found and that the project does not use yet
//! (specification 25 §5.2). It opens by itself for what the user would want to know of: a runtime that
//! announces itself, a chip, or a board that was just plugged in. Everything else comes with a search that
//! the user starts, and stays until the shelf is closed.

use std::collections::BTreeSet;

use serde_json::{json, Value};
use trust_runtime::io::ethercat_module_kind;
use trust_runtime::search::{joined, FoundDevice, Identity, ProtocolFind, SourceId, UsbRole};

use super::known::{Index, Shown};
use super::options::{by_default, reaches};
use super::thing::{is_own, is_silent_controller, Kind, Thing};
use super::ways::{ways, Goal};
use super::{usb, Around, Canvas, Origin};
use crate::request::ViewOptions;
use crate::texts::found as texts;
use crate::texts::search as search_texts;
use crate::view::types::{
    Action, Confirm, Emphasis, FoundCard, Known, Op, Pane, Row, Shelf, Tone, UiOp,
};

/// One found device and where it comes from.
struct Seen {
    device: FoundDevice,
    /// Where it was found.
    origin: Origin,
    /// Whether the user's own search found it, or searches the place that it is at.
    asked: bool,
}

/// The shelf of what is `around`, beside `canvas`.
#[must_use]
pub(crate) fn shelf(canvas: Canvas<'_>, around: &Around, view: &ViewOptions) -> Shelf {
    let index = Index::of(canvas);
    let chosen = view.adding_to.as_deref().or(view.selected.as_deref());
    let mut cards: Vec<FoundCard> = seen(around)
        .iter()
        .filter(|seen| !view.dismissed.contains(&seen.device.id))
        .filter_map(|seen| {
            let ignored = around.choices.ignored.contains(&seen.device.id);
            if ignored && !around.choices.show_ignored {
                return None;
            }
            let thing = Thing::of(&seen.device, &around.own)?;
            let shown = index.item(&thing, &seen.origin);
            if !seen.asked && (shown.is_some() || !comes_by_itself(&thing)) {
                return None;
            }
            let goal = Goal::of(canvas, &seen.origin, chosen);
            let used = |find: &ProtocolFind| index.user(&seen.device, find, &seen.origin).is_some();
            Some(card(&thing, shown, &used, &goal, ignored))
        })
        .collect();
    let place = |card: &FoundCard| {
        let first = around.order.iter().position(|id| *id == card.id);
        (card.known.is_some(), first.unwrap_or(usize::MAX))
    };
    cards.sort_by_key(place);
    let known = cards.iter().filter(|card| card.known.is_some()).count();
    let new = cards.len() - known;
    let asked = around.asked.as_ref();
    let error_text = asked.and_then(|asked| asked.error.clone());
    let running = asked.is_some_and(|asked| asked.error.is_none() && asked.status.running());
    let ended = asked.is_some() && !running && error_text.is_none();
    Shelf {
        open: asked.is_some() || !cards.is_empty(),
        title: title(canvas, around),
        summary: error_text
            .is_none()
            .then(|| texts::summary(new, known, running))
            .filter(|_| running || !cards.is_empty()),
        progress: asked
            .filter(|_| running)
            .and_then(|asked| asked.status.progress()),
        empty_text: (ended && cards.is_empty()).then(|| {
            if looks_for_some_only(around) {
                texts::NOTHING_OF_THE_CHOSEN.to_owned()
            } else {
                texts::nothing(searcher(canvas, around))
            }
        }),
        error_text,
        cards,
        known_heading: texts::KNOWN_ALREADY.to_owned(),
        actions: actions(around, running),
        close: Some(quiet(
            "close",
            texts::CLOSE,
            search(json!({ "verb": "close" })),
        )),
        put_aside: texts::PUT_ASIDE.to_owned(),
    }
}

/// Whether the project has left out kinds of things that a search looks for by itself.
fn looks_for_some_only(around: &Around) -> bool {
    let Some(chosen) = &around.choices.kinds else {
        return false;
    };
    let origin = around
        .asked
        .as_ref()
        .map_or(&Origin::Here, |asked| &asked.origin);
    SourceId::ALL
        .into_iter()
        .filter(|kind| reaches(origin, *kind) && by_default(*kind))
        .any(|kind| !chosen.iter().any(|name| name == kind.as_str()))
}

/// Everything that was found, each thing once. What the user's search found inside a runtime stands
/// beside what this computer sees by itself, and wins where both found the same.
fn seen(around: &Around) -> Vec<Seen> {
    let nothing = Vec::new();
    let (origin, found) = around
        .asked
        .as_ref()
        .map_or((&Origin::Here, &nothing), |asked| {
            (&asked.origin, &asked.status.devices)
        });
    if *origin == Origin::Here {
        let asked = around.asked.is_some();
        return on_one_bus(joined(around.here.iter().chain(found)))
            .into_iter()
            .map(|device| Seen {
                device,
                origin: Origin::Here,
                asked,
            })
            .collect();
    }
    // What is on a port of this computer is that, although a runtime of this computer found it too.
    let plugged_in =
        |device: &FoundDevice| on_a_port(device) && around.here.iter().any(|own| same(own, device));
    let found: Vec<FoundDevice> = found
        .iter()
        .filter(|device| !plugged_in(device))
        .cloned()
        .collect();
    let here: Vec<Seen> = around
        .here
        .iter()
        .filter(|device| !found.iter().any(|other| same(device, other)))
        .cloned()
        .map(|device| Seen {
            device,
            origin: Origin::Here,
            asked: false,
        })
        .collect();
    on_one_bus(found)
        .into_iter()
        .map(|device| Seen {
            device,
            origin: origin.clone(),
            asked: true,
        })
        .chain(here)
        .collect()
}

/// Whether `device` is something on a USB or serial port.
fn on_a_port(device: &FoundDevice) -> bool {
    device
        .finds
        .iter()
        .any(|find| matches!(find.identity, Identity::Usb(_) | Identity::Serial(_)))
}

/// Whether two searches from different places found the same thing.
fn same(one: &FoundDevice, other: &FoundDevice) -> bool {
    let shares = |one: &[String], other: &[String]| one.iter().any(|name| other.contains(name));
    let network = |device: &FoundDevice| -> Vec<String> {
        let own = |address: &&String| !is_own(address, &[]);
        device.addresses.iter().filter(own).cloned().collect()
    };
    shares(&network(one), &network(other))
        || shares(&one.ams_net_ids, &other.ams_net_ids)
        || shares(&one.usb_serials, &other.usb_serials)
        || shares(&one.runtime_ids, &other.runtime_ids)
        || (one.id == other.id && on_a_port(one))
}

/// `devices` with the terminals of one `EtherCAT` bus as one device: the bus is what a runtime connects to.
fn on_one_bus(devices: Vec<FoundDevice>) -> Vec<FoundDevice> {
    let mut all: Vec<FoundDevice> = Vec::new();
    for mut device in devices {
        let adapter = device.finds.iter().find_map(|find| match &find.identity {
            Identity::Ethercat(module) => Some(module.adapter.clone()),
            _ => None,
        });
        if let Some(adapter) = adapter {
            device.id = format!("dev:ethercat:{adapter}");
            if let Some(bus) = all.iter_mut().find(|bus| bus.id == device.id) {
                bus.finds.append(&mut device.finds);
                continue;
            }
        }
        all.push(device);
    }
    all
}

/// Whether the shelf opens for it although nobody searched.
fn comes_by_itself(thing: &Thing<'_>) -> bool {
    !thing.runtimes.is_empty()
        || thing.on_usb_network()
        || thing.usb.is_some_and(|usb| {
            matches!(usb.role, UsbRole::ChipController | UsbRole::TrustRuntime)
                || usb::installable(usb).is_some()
        })
}

fn card(
    thing: &Thing<'_>,
    shown: Option<Shown>,
    used: &dyn Fn(&ProtocolFind) -> bool,
    goal: &Goal,
    ignored: bool,
) -> FoundCard {
    let title = thing.title();
    let ways = ways(thing, goal, shown.is_some(), used);
    let what = thing.what();
    let mut more = ways.more;
    if goal.project {
        more.push(ignore(&thing.device.id, ignored));
    }
    FoundCard {
        id: thing.device.id.clone(),
        symbol: thing.symbol(),
        what: (what != title).then_some(what),
        place: thing.place(),
        via: thing.via().to_owned(),
        note: note(thing, ignored),
        details: details(thing),
        known: shown.map(|shown| known(shown, &title)),
        add: ways.add,
        reason: ways.reason,
        more,
        title,
    }
}

/// What the user should know before adding it.
fn note(thing: &Thing<'_>, ignored: bool) -> Option<String> {
    if ignored {
        return Some(texts::IGNORED.to_owned());
    }
    if thing.simulated() {
        return Some(texts::SIMULATED.to_owned());
    }
    if thing.kind() == Kind::Computer && !thing.runtimes.is_empty() {
        let names: Vec<&str> = thing
            .runtimes
            .iter()
            .map(|runtime| runtime.name.trim())
            .filter(|name| !name.is_empty())
            .collect();
        return (!names.is_empty()).then(|| texts::runs(&names));
    }
    let terminals = terminals(thing).len();
    if terminals > 0 {
        return Some(texts::terminals(terminals));
    }
    if thing.kind() == Kind::Device && thing.services.iter().all(|find| is_silent_controller(find))
    {
        return Some(texts::SILENT_CONTROLLER.to_owned());
    }
    thing.usb.and_then(usb::note)
}

/// The terminals of an `EtherCAT` bus, each at its place.
fn terminals(thing: &Thing<'_>) -> Vec<(u16, String)> {
    let mut terminals: Vec<(u16, String)> = thing
        .services
        .iter()
        .filter_map(|find| match &find.identity {
            Identity::Ethercat(module) => Some((module.slot, module.model.trim().to_owned())),
            _ => None,
        })
        .collect();
    terminals.sort();
    terminals
}

/// What a card tells whoever points at it; for a bus, its terminals.
fn details(thing: &Thing<'_>) -> Vec<Row> {
    let terminals = terminals(thing);
    if terminals.is_empty() {
        return thing.details();
    }
    terminals
        .into_iter()
        .map(|(place, model)| {
            let known = ethercat_module_kind(&model).is_some();
            Row {
                label: texts::terminal_at(place),
                tone: (!known).then_some(Tone::Warning),
                wide: !known,
                value: if known {
                    model
                } else {
                    texts::unknown_module(&model)
                },
                copy: None,
                link: None,
            }
        })
        .collect()
}

fn known(shown: Shown, title: &str) -> Known {
    Known {
        text: if shown.name == title {
            texts::ON_THE_CANVAS.to_owned()
        } else {
            texts::on_the_canvas_as(&shown.name)
        },
        show: quiet(
            "show",
            texts::SHOW,
            Op::Ui {
                ui: UiOp::Focus { item: shown.item },
            },
        ),
    }
}

/// `Ignore`: the project leaves this device out of every search from now on.
fn ignore(device: &str, ignored: bool) -> Action {
    let label = if ignored {
        search_texts::STOP_IGNORING
    } else {
        search_texts::IGNORE
    };
    let change = json!({ "kind": "ignore", "device": device, "ignored": !ignored });
    quiet(
        "ignore",
        label,
        search(json!({ "verb": "choose", "change": change })),
    )
}

fn title(canvas: Canvas<'_>, around: &Around) -> String {
    searcher(canvas, around).map_or_else(|| texts::AROUND_THIS_COMPUTER.to_owned(), texts::found_by)
}

/// The runtime that searched, unless this computer did.
fn searcher<'a>(canvas: Canvas<'a>, around: &Around) -> Option<&'a str> {
    let Origin::Runtime(id) = &around.asked.as_ref()?.origin else {
        return None;
    };
    let mut runtimes = canvas
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes);
    let runtime = runtimes.find(|runtime| runtime.id.as_str() == id)?;
    Some(runtime.name.as_str())
}

/// `Cancel` while a search runs and `Search again` after one, and the options of the search. The first
/// search starts from the toolbar.
fn actions(around: &Around, running: bool) -> Vec<Action> {
    let again = around.asked.as_ref().map(|asked| {
        if running {
            return quiet("cancel", texts::CANCEL, search(json!({ "verb": "cancel" })));
        }
        // A search that read a fieldbus asks before it reads it again.
        let confirm = asked.fieldbus.then(|| Confirm {
            text: search_texts::ethercat_confirmation(None),
            confirm: search_texts::SEARCH.to_owned(),
            cancel: texts::CANCEL.to_owned(),
        });
        Action {
            confirm,
            ..quiet(
                "again",
                texts::SEARCH_AGAIN,
                search(json!({
                    "verb": "again",
                    "confirm_fieldbus_scan": asked.fieldbus,
                })),
            )
        }
    });
    let options = quiet(
        "options",
        texts::OPTIONS,
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::SearchOptions,
            },
        },
    );
    again.into_iter().chain([options]).collect()
}

/// The search of this computer for everything that it can find.
#[must_use]
pub(crate) fn start_here() -> Op {
    search(json!({ "verb": "start", "origin": "this_host" }))
}

fn search(request: Value) -> Op {
    Op::Search { request }
}

fn quiet(id: &str, label: &str, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Quiet,
        confirm: None,
        op,
    }
}

/// The cards of `shelf` that are shown for the first time, for the order that they keep.
#[must_use]
pub(crate) fn newly_shown(shelf: &Shelf, order: &[String]) -> Vec<String> {
    let known: BTreeSet<&String> = order.iter().collect();
    shelf
        .cards
        .iter()
        .map(|card| &card.id)
        .filter(|id| !known.contains(id))
        .cloned()
        .collect()
}
