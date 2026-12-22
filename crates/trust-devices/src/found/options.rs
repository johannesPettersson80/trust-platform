//! The options of the search (specification 25 §2): an address to look at, the kinds of things to look for,
//! and the place to search from; then how each kind of the last search ended, and what the project says of it.
//! Nobody needs them for a first search, which looks for everything that this computer can reach.

use serde_json::{json, Value};
use trust_runtime::search::{Identity, SourceId, SourceProgress, SourceState};
use trust_runtime::security::{required_role_for_control_request, AccessRole};

use super::thing::is_silent_controller;
use super::{compare, Around, Asked, Canvas, Origin};
use crate::texts::graph;
use crate::texts::search as texts;
use crate::view::types::{
    Action, Confirm, Emphasis, HostEffect, KindChoice, KindGroup, Op, OriginChoice, Runtime,
    SearchOptions, ShowIgnored, SourceRow, TargetsInput, Tone,
};

/// The ports that a `TwinCAT` controller is asked on when the setting names none.
const DEFAULT_ADS_PORTS: [u16; 6] = [301, 501, 851, 852, 853, 854];

/// The kinds, in the groups that say where they are.
const GROUPS: [(&str, &[SourceId]); 3] = [
    (
        texts::IN_THE_NETWORK,
        &[
            SourceId::TrustRuntime,
            SourceId::Computer,
            SourceId::Ads,
            SourceId::Opcua,
            SourceId::Mqtt,
            SourceId::ModbusTcp,
        ],
    ),
    (
        texts::ON_THE_COMPUTER,
        &[SourceId::Usb, SourceId::Serial],
    ),
    (
        texts::AT_A_RUNTIME,
        &[SourceId::Ethercat, SourceId::Gpio],
    ),
];

/// Whether a search from `origin` can look for `kind` at all. EtherCAT and the pins belong to a runtime,
/// other computers are reached from this one alone, and no version of truST reads Bluetooth yet.
#[must_use]
pub(crate) fn reaches(origin: &Origin, kind: SourceId) -> bool {
    match kind {
        SourceId::Bluetooth => false,
        SourceId::Computer => *origin == Origin::Here,
        SourceId::Ethercat | SourceId::Gpio => *origin != Origin::Here,
        _ => true,
    }
}

/// Whether `kind` is searched for when nobody has chosen the kinds: all but the bus of a machine, which only
/// an own decision touches.
#[must_use]
pub(crate) fn by_default(kind: SourceId) -> bool {
    kind != SourceId::Ethercat
}

/// The runtime that a search runs in, as the canvas shows it.
struct Place<'a> {
    runtime: &'a Runtime,
    /// What the panel may do there.
    role: Option<AccessRole>,
}

/// The options, for the choices and the last search of `around`.
#[must_use]
pub(crate) fn options(canvas: Canvas<'_>, around: &Around, ads_ports: &[u16]) -> SearchOptions {
    let runtimes: Vec<&Runtime> = canvas
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .collect();
    let choices = &around.choices;
    let place = match &choices.origin {
        Origin::Here => None,
        Origin::Runtime(id) => runtimes
            .iter()
            .find(|runtime| runtime.id.as_str() == id)
            .map(|runtime| Place {
                runtime,
                role: role(canvas, runtime),
            }),
    };
    let nobody = !runtimes.iter().any(|runtime| runtime.answers);
    let groups: Vec<KindGroup> = GROUPS
        .into_iter()
        .map(|(label, kinds)| KindGroup {
            label: label.to_owned(),
            kinds: kinds
                .iter()
                .map(|kind| choice(*kind, around, place.as_ref(), nobody))
                .collect(),
        })
        .collect();
    let asked = around.asked.as_ref();
    let running = asked.is_some_and(|asked| asked.error.is_none() && asked.status.running());
    let compared = choices
        .compare
        .then(|| compare::with_project(canvas, around))
        .flatten();
    SearchOptions {
        title: texts::TITLE.to_owned(),
        close_label: texts::CLOSE.to_owned(),
        heading_targets: texts::HEADING_TARGETS.to_owned(),
        targets: TargetsInput {
            hosts_label: texts::HOSTS.to_owned(),
            cidr_label: texts::CIDR.to_owned(),
            hosts_placeholder: texts::HOSTS_EXAMPLE.to_owned(),
            cidr_placeholder: texts::CIDR_EXAMPLE.to_owned(),
        },
        heading_kinds: texts::HEADING_KINDS.to_owned(),
        heading_from: texts::HEADING_FROM.to_owned(),
        from_help: texts::FROM_HELP.to_owned(),
        from: from(&choices.origin, &runtimes),
        search: if running {
            action(
                "cancel",
                texts::CANCEL,
                Emphasis::Secondary,
                json!({ "verb": "cancel" }),
            )
        } else {
            start(&choices.origin, place.as_ref(), &groups)
        },
        ports: Action {
            op: Op::Host {
                effect: HostEffect::OpenSettings {
                    query: texts::ADS_PORTS_SETTING.to_owned(),
                },
            },
            ..action("ads_ports", texts::ADS_PORTS, Emphasis::Quiet, Value::Null)
        },
        groups,
        show_ignored: ShowIgnored {
            label: texts::SHOW_IGNORED.to_owned(),
            checked: choices.show_ignored,
            action: change(
                "show_ignored",
                texts::SHOW_IGNORED,
                json!({ "kind": "show_ignored", "shown": !choices.show_ignored }),
            ),
        },
        heading_results: texts::HEADING_RESULTS.to_owned(),
        results: asked.map_or_else(Vec::new, |asked| results(asked, ads_ports)),
        update_text: asked
            .is_some_and(|asked| asked.status.unknown)
            .then(|| texts::UPDATE_TRUST.to_owned()),
        compare_with: comparing(asked, compared.is_some()),
        compare: compared,
        error_text: choices.error.clone(),
    }
}

/// What the runtime allows the panel, as it says it itself.
fn role(canvas: Canvas<'_>, runtime: &Runtime) -> Option<AccessRole> {
    let endpoint = runtime.control_endpoint.as_deref()?;
    canvas.facts.statuses.get(endpoint.trim())?.role
}

/// One kind with its tick, or why it has none.
fn choice(
    kind: SourceId,
    around: &Around,
    place: Option<&Place<'_>>,
    nobody: bool,
) -> KindChoice {
    let choices = &around.choices;
    let blocked = blocked(kind, &choices.origin, place, nobody);
    let ticked = choices.kinds.as_ref().map_or_else(
        || by_default(kind),
        |kinds| kinds.iter().any(|name| name == kind.as_str()),
    );
    let checked = blocked.is_none() && ticked;
    let label = texts::source_name(kind.as_str());
    KindChoice {
        source: kind.as_str().to_owned(),
        checked,
        enabled: blocked.is_none(),
        action: blocked.is_none().then(|| {
            change(
                "select",
                &label,
                json!({ "kind": "select", "source": kind.as_str(), "checked": !checked }),
            )
        }),
        note: blocked.or_else(|| note(kind).map(str::to_owned)),
        label,
    }
}

/// Why `kind` cannot be searched for from `origin`.
fn blocked(
    kind: SourceId,
    origin: &Origin,
    place: Option<&Place<'_>>,
    nobody: bool,
) -> Option<String> {
    if !reaches(origin, kind) {
        return Some(
            match kind {
                SourceId::Computer => texts::ONLY_THIS_COMPUTER,
                _ if nobody => texts::START_A_RUNTIME,
                _ => texts::CHOOSE_A_RUNTIME,
            }
            .to_owned(),
        );
    }
    if *origin == Origin::Here {
        return None;
    }
    let Some(place) = place else {
        return Some(texts::RUNTIME_GONE.to_owned());
    };
    if !place.runtime.answers {
        return Some(texts::does_not_answer(&place.runtime.name));
    }
    let role = place.role.filter(|_| kind == SourceId::Ethercat)?;
    let needed = required_role_for_control_request(
        "comm.search.start",
        Some(&json!({ "confirm_fieldbus_scan": true })),
    );
    (!role.allows(needed))
        .then(|| graph::role_needed("Searching the bus", needed.as_str(), role.as_str()))
}

fn note(kind: SourceId) -> Option<&'static str> {
    match kind {
        SourceId::ModbusTcp => Some(texts::MODBUS_NOTE),
        SourceId::Opcua | SourceId::Mqtt => Some(texts::ANNOUNCED_NOTE),
        SourceId::Computer => Some(texts::COMPUTERS_NOTE),
        SourceId::Ethercat => Some(texts::FIELDBUS_NOTE),
        _ => None,
    }
}

/// The places to search from: this computer, then every runtime.
fn from(chosen: &Origin, runtimes: &[&Runtime]) -> Vec<OriginChoice> {
    let choice = |label: &str, origin: Origin, reason: Option<String>| OriginChoice {
        label: label.to_owned(),
        enabled: reason.is_none(),
        selected: *chosen == origin,
        reason,
        action: change(
            "origin",
            label,
            json!({ "kind": "origin", "origin": origin_body(&origin) }),
        ),
    };
    std::iter::once(choice(graph::THIS_COMPUTER, Origin::Here, None))
        .chain(runtimes.iter().map(|runtime| {
            choice(
                &runtime.name,
                Origin::Runtime(runtime.id.as_str().to_owned()),
                (!runtime.answers).then(|| texts::does_not_answer(&runtime.name)),
            )
        }))
        .collect()
}

/// The place as a search request names it.
fn origin_body(origin: &Origin) -> Value {
    match origin {
        Origin::Here => json!("this_host"),
        Origin::Runtime(id) => json!({ "runtime": id }),
    }
}

/// `Search`, which asks before it touches a fieldbus.
fn start(origin: &Origin, place: Option<&Place<'_>>, groups: &[KindGroup]) -> Action {
    let kinds = || groups.iter().flat_map(|group| &group.kinds);
    let fieldbus = kinds().any(|kind| kind.checked && kind.source == SourceId::Ethercat.as_str());
    let mut request = json!({ "verb": "start", "origin": origin_body(origin) });
    if fieldbus {
        request["confirm_fieldbus_scan"] = json!(true);
    }
    let reason = match (origin, place) {
        (Origin::Runtime(_), None) => Some(texts::RUNTIME_GONE.to_owned()),
        (Origin::Runtime(_), Some(place)) if !place.runtime.answers => {
            Some(texts::does_not_answer(&place.runtime.name))
        }
        _ if !kinds().any(|kind| kind.checked) => Some(texts::TICK_A_KIND.to_owned()),
        _ => None,
    };
    Action {
        enabled: reason.is_none(),
        reason,
        confirm: fieldbus.then(|| Confirm {
            text: texts::ethercat_confirmation(place.and_then(adapter).as_deref()),
            confirm: texts::SEARCH.to_owned(),
            cancel: texts::CANCEL.to_owned(),
        }),
        ..action("search", texts::SEARCH, Emphasis::Primary, request)
    }
}

/// The port of the runtime's own EtherCAT connection.
fn adapter(place: &Place<'_>) -> Option<String> {
    place
        .runtime
        .connections
        .iter()
        .filter(|connection| connection.protocol == "ethercat")
        .find_map(|connection| connection.params.as_ref()?["adapter"].as_str())
        .map(str::to_owned)
}

/// How each kind of the last search ended.
fn results(asked: &Asked, ads_ports: &[u16]) -> Vec<SourceRow> {
    asked
        .status
        .sources
        .iter()
        .map(|source| {
            let (word, tone) = match source.state {
                SourceState::Searching => (texts::SEARCHING.to_owned(), Tone::Neutral),
                SourceState::Found => {
                    let count = source.count.unwrap_or_default();
                    let tone = if count > 0 { Tone::Ok } else { Tone::Neutral };
                    (texts::found(count), tone)
                }
                SourceState::TimedOut => (
                    texts::unfinished(source.count.unwrap_or_default()),
                    Tone::Neutral,
                ),
                SourceState::Cancelled => (texts::CANCELLED.to_owned(), Tone::Neutral),
                SourceState::Skipped => (texts::SKIPPED.to_owned(), Tone::Muted),
            };
            let ports = if ads_ports.is_empty() {
                &DEFAULT_ADS_PORTS[..]
            } else {
                ads_ports
            };
            SourceRow {
                label: texts::source_name(source.id.as_str()),
                word,
                tone,
                reason: if silent_controllers(asked, source) {
                    Some(texts::silent_controllers(ports))
                } else {
                    source.reason.clone()
                },
            }
        })
        .collect()
}

/// Whether the search found `TwinCAT` controllers of which no port answered.
fn silent_controllers(asked: &Asked, source: &SourceProgress) -> bool {
    let mut controllers = asked
        .status
        .devices
        .iter()
        .flat_map(|device| &device.finds)
        .filter(|find| matches!(find.identity, Identity::Ads(_)))
        .peekable();
    source.id == SourceId::Ads
        && controllers.peek().is_some()
        && controllers.all(is_silent_controller)
}

/// `Compare with project`, or why there is nothing to compare.
fn comparing(asked: Option<&Asked>, shown: bool) -> Action {
    let reason = compare::blocked(asked);
    Action {
        enabled: reason.is_none(),
        reason: reason.map(str::to_owned),
        ..change(
            "compare",
            if shown {
                texts::HIDE_COMPARISON
            } else {
                texts::COMPARE
            },
            json!({ "kind": "compare", "shown": !shown }),
        )
    }
}

/// An action that changes one of the choices.
fn change(id: &str, label: &str, change: Value) -> Action {
    action(
        id,
        label,
        Emphasis::Quiet,
        json!({ "verb": "choose", "change": change }),
    )
}

fn action(id: &str, label: &str, emphasis: Emphasis, request: Value) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op: Op::Search { request },
    }
}
