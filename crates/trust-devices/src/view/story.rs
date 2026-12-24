//! What the panel of an item says first (specification 25 §5.12): what its state means here,
//! what is wrong, why and what helps, and the few facts that matter most.
//!
//! The title of a problem is what the runtime or the connection reported. Where that names no
//! cause, the text says what to check for this protocol; it never presents a guess as the cause.

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use trust_runtime::config::fleet_manifest::{FleetStartFailure, PortClash};

use super::states::{self, Reported};
use super::status::{ProgramState, RuntimeStatus};
use super::types::{
    Action, Computer, Connection, Device, Emphasis, HostEffect, Inspector, ItemId, Op, Pane,
    PeerWire, Pill, Problem, Runtime, Tile, Tone, UiOp, Wrong,
};
use crate::texts::cards;
use crate::texts::connections;
use crate::texts::graph;
use crate::texts::story as texts;
use crate::topology::{ConnectorStatus, ManagedRuntime};
use trust_runtime_client::UnknownCertificate;

/// What the runtime's contact shows, for its problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// It asks for a token that was not given.
    TokenMissing,
    /// It refused the token.
    TokenRejected,
    /// It shows a certificate that this computer does not trust yet.
    UnknownCertificate(UnknownCertificate),
    /// Nothing answers at its address.
    Unreachable,
    /// It did not answer in time.
    Unanswered,
    /// Its program stopped on a fault.
    Faulted,
    /// It did not start.
    NotStarted,
}

/// The problem of a runtime. `reason` is what the runtime or its start reported, `address` where
/// it is, `token` what tells of its access token, `silent_for` how long ago it last answered, and `actions`
/// what its panel offers.
pub(crate) fn runtime_problem(
    trouble: Trouble,
    reason: Option<&str>,
    address: Option<&str>,
    token: &str,
    silent_for: Option<Duration>,
    actions: &[Action],
) -> Problem {
    let reason = reason.map(str::trim).filter(|reason| !reason.is_empty());
    let (tone, title, text, fixes): (_, _, _, &[&str]) = match trouble {
        Trouble::TokenMissing => (
            Tone::Warning,
            texts::TOKEN_MISSING.to_owned(),
            Some(token.to_owned()),
            &["set_auth_token"],
        ),
        Trouble::TokenRejected => (
            Tone::Warning,
            texts::TOKEN_REJECTED.to_owned(),
            Some(token.to_owned()),
            &["set_auth_token"],
        ),
        Trouble::UnknownCertificate(certificate) => (
            if certificate.changed {
                Tone::Error
            } else {
                Tone::Warning
            },
            texts::unknown_certificate(certificate.changed).to_owned(),
            Some(texts::certificate_check(certificate)),
            &["trust_certificate"],
        ),
        Trouble::Unreachable => (
            Tone::Warning,
            texts::nothing_answers(address),
            Some(texts::unreachable_check(silent_for)),
            &["try_again"],
        ),
        Trouble::Unanswered => (
            Tone::Warning,
            texts::NO_ANSWER.to_owned(),
            Some(texts::ASKED_AGAIN.to_owned()),
            &["try_again"],
        ),
        Trouble::Faulted => (
            Tone::Error,
            texts::PROGRAM_FAULT.to_owned(),
            Some(reason.map_or_else(|| texts::PROGRAM_FAULT_CHECK.to_owned(), str::to_owned)),
            &["restart", "program_start", "start", "logs"],
        ),
        Trouble::NotStarted => (
            Tone::Error,
            texts::NOT_STARTED.to_owned(),
            Some(reason.map_or_else(|| texts::NOT_STARTED_CHECK.to_owned(), str::to_owned)),
            &["start", "logs"],
        ),
    };
    Problem {
        tone,
        title,
        text,
        fix: chosen(actions, fixes),
    }
}

/// The problem of the runtime `item` of this computer that did not start or cannot: a port of
/// another program, an error of the program in its folder, or what the runtime said itself.
/// `managed` is none for the simulator, which takes no port.
pub(crate) fn not_started(
    item: &ItemId,
    managed: Option<&ManagedRuntime>,
    failure: &FleetStartFailure,
    folder: Option<&Path>,
    actions: &[Action],
) -> Problem {
    let start = chosen(actions, &["start"]);
    let clash = failure.ports.and_then(PortClash::first);
    if let (Some(managed), Some(port)) = (managed, clash) {
        let use_port = Action {
            id: "use_port".to_owned(),
            label: texts::USE_FREE_PORT.to_owned(),
            enabled: true,
            reason: None,
            emphasis: Emphasis::Primary,
            confirm: None,
            op: Op::Rust {
                action: "runtime.use_free_ports".to_owned(),
                payload: json!({
                    "runtime": item.as_str(),
                    "name": managed.name,
                    "pane": format!("inspector:{}", item.as_str()),
                }),
            },
        };
        return Problem {
            tone: Tone::Warning,
            title: texts::port_in_use(port.taken),
            text: Some(texts::PORT_IN_USE_BY.to_owned()),
            fix: [use_port].into_iter().chain(start).collect(),
        };
    }
    let Some(place) = &failure.place else {
        return runtime_problem(
            Trouble::NotStarted,
            Some(&failure.reason),
            None,
            texts::TOKEN_WHERE,
            None,
            actions,
        );
    };
    let file = Path::new(&place.file);
    let name = file
        .file_name()
        .map_or_else(|| place.file.clone(), |name| name.display().to_string());
    let path = folder.map_or_else(|| file.to_owned(), |folder| folder.join(file));
    let open = Action {
        id: "open_file".to_owned(),
        label: texts::OPEN_FILE.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Primary,
        confirm: None,
        op: Op::Host {
            effect: HostEffect::OpenDocument {
                path: path.display().to_string(),
                line: usize::try_from(place.line).ok(),
            },
        },
    };
    Problem {
        tone: Tone::Error,
        title: texts::PROGRAM_ERROR.to_owned(),
        text: Some(texts::error_at(&name, place.line, &failure.reason)),
        fix: [open].into_iter().chain(start).collect(),
    }
}

/// The actions of `ids`, in that order, that are allowed now.
fn chosen(actions: &[Action], ids: &[&str]) -> Vec<Action> {
    ids.iter()
        .filter_map(|id| {
            actions
                .iter()
                .find(|action| action.id == *id && action.enabled)
        })
        .cloned()
        .collect()
}

/// The tiles of a runtime that answered: the cycle of its program and how long that has been up,
/// both only of a started program, and its version, which is these tools' own for the `simulator`.
/// One that is `moving` has no answer for a moment, and keeps its tiles in place without their
/// values.
pub(crate) fn runtime_tiles(
    status: Option<&RuntimeStatus>,
    update: Option<&str>,
    simulator: bool,
    moving: bool,
) -> Vec<Tile> {
    let tile = |label: &str, value: String, note: Option<String>, tone: Option<Tone>| Tile {
        label: label.to_owned(),
        value,
        note,
        tone,
    };
    if moving {
        return [graph::ROW_CYCLE, graph::ROW_UP_FOR]
            .into_iter()
            .chain((!simulator).then_some(graph::ROW_VERSION))
            .map(|label| tile(label, texts::NO_VALUE.to_owned(), None, None))
            .collect();
    }
    let Some(status) = status else {
        return Vec::new();
    };
    let mut tiles = Vec::new();
    let started = status.is_started();
    if let Some(last) = status.cycle_last_ms.filter(|_| started) {
        tiles.push(tile(
            graph::ROW_CYCLE,
            graph::milliseconds(&super::runtimes::format_ms(last)),
            status
                .cycle_max_ms
                .map(|max| texts::longest(&graph::milliseconds(&super::runtimes::format_ms(max)))),
            None,
        ));
    }
    if let Some(uptime) = status.uptime_ms.filter(|_| started) {
        // The runtime counts no fault before the first cycle, such as one of the program's start.
        let faulted = u64::from(status.state == Some(ProgramState::Faulted));
        let faults = status.faults.unwrap_or_default().max(faulted);
        tiles.push(tile(
            graph::ROW_UP_FOR,
            graph::duration(uptime / 1_000),
            Some(texts::faults(faults)),
            Some(if faults == 0 { Tone::Ok } else { Tone::Warning }),
        ));
    }
    if let Some(version) = status.version.as_ref().filter(|_| !simulator) {
        tiles.push(tile(
            graph::ROW_VERSION,
            version.clone(),
            Some(update.map_or_else(|| texts::UP_TO_DATE.to_owned(), str::to_owned)),
            Some(if update.is_some() {
                Tone::Warning
            } else {
                Tone::Ok
            }),
        ));
    }
    tiles
}

/// The tiles of a connection: how long ago one that is lost answered, how fast it answers, and how
/// many of its signals are good.
pub(crate) fn connection_tiles(
    last_seen: Option<&str>,
    response_time: Option<&str>,
    connector: Option<&ConnectorStatus>,
    own_server: bool,
) -> Vec<Tile> {
    let tile = |label: &str, value: String, tone: Option<Tone>| Tile {
        label: label.to_owned(),
        value,
        note: None,
        tone,
    };
    let mut tiles: Vec<Tile> = [
        (connections::ROW_LAST_SEEN, last_seen),
        (connections::ROW_RESPONSE_TIME, response_time),
    ]
    .into_iter()
    .filter_map(|(label, value)| Some(tile(label, value?.to_owned(), None)))
    .collect();
    if let Some(counts) = connector.map(|connector| &connector.point_counts) {
        let bad = counts.degraded.saturating_add(counts.unavailable);
        if counts.good + bad > 0 {
            tiles.push(tile(
                connections::ROW_VARIABLES,
                texts::good_signals(counts.good, bad, own_server),
                (bad > 0).then_some(Tone::Warning),
            ));
        }
    }
    tiles
}

/// What the state of a connection means here, in one sentence. One that `waits` for more than a start of its
/// runtime does not promise that the start brings it.
pub(crate) fn connection_about(
    reported: Reported<'_>,
    runtime: &str,
    waits: bool,
) -> Option<String> {
    let health = reported.health.trim().to_ascii_lowercase();
    if matches!(health.as_str(), "disabled" | "switched_off") {
        let of_program = health == "switched_off" || states::is_socket(reported.protocol);
        let about = if of_program {
            texts::SWITCHED_OFF
        } else {
            texts::TURNED_OFF
        };
        return Some(about.to_owned());
    }
    if health == "closed" {
        return Some(texts::CLOSED.to_owned());
    }
    if let Some(why) = reported.left_out {
        return Some(why.to_owned());
    }
    if health == "connecting" && states::is_service(reported.protocol) {
        return None;
    }
    let of_a_network = !states::is_built_in(reported.protocol);
    if health == "in_use" && reported.runs == Some(true) {
        return of_a_network.then(|| texts::does_not_say(runtime));
    }
    let idle = matches!(
        health.as_str(),
        "configured_policy" | "configured" | "in_use" | "stopped" | "pending" | "unknown" | ""
    );
    (idle && reported.runs == Some(false) && !waits).then(|| {
        if of_a_network {
            texts::start_it(runtime)
        } else {
            texts::works_while_it_runs(runtime)
        }
    })
}

/// What the runtime knows about a failure beside its reason.
#[derive(Debug, Clone, Default)]
pub(crate) struct Evidence {
    /// What the runtime reported.
    pub(crate) reason: String,
    /// The cause and what to check, where the runtime itself names them, as a socket block does.
    pub(crate) check: Option<String>,
    /// The IDs of the actions that help, those that the connection offers.
    pub(crate) fix: &'static [&'static str],
}

/// The problem of a connection: the reason that its runtime reported, and what to check. One whose saved
/// settings are not in use yet says what it `waits` for, with the button that brings it about.
pub(crate) fn connection_problem(
    reported: Reported<'_>,
    state: &Pill,
    evidence: Evidence,
    address: Option<&str>,
    waits: Option<(String, Option<Action>)>,
    actions: &[Action],
) -> Option<Problem> {
    let troubled = matches!(state.tone, Tone::Error | Tone::Warning);
    if let (Some((text, next)), false) = (&waits, troubled) {
        return Some(not_in_use_yet(text.clone(), next.clone()));
    }
    if states::is_unused(reported) {
        let channels = states::has_channels(reported.protocol);
        return Some(Problem {
            tone: Tone::Neutral,
            title: if channels {
                texts::NO_CHANNELS
            } else {
                texts::NO_VARIABLES
            }
            .to_owned(),
            text: Some(
                if channels {
                    texts::ADD_CHANNELS
                } else {
                    texts::ADD_VARIABLES
                }
                .to_owned(),
            ),
            fix: chosen(
                actions,
                if channels {
                    &["settings"]
                } else {
                    &["browse", "test"]
                },
            ),
        });
    }
    if !troubled {
        return None;
    }
    let mut problem = Problem {
        tone: state.tone,
        title: texts::sentence(without_address(&evidence.reason, address))
            .unwrap_or_else(|| texts::NO_REASON.to_owned()),
        text: evidence
            .check
            .or_else(|| texts::check(reported.protocol, address)),
        fix: chosen(actions, evidence.fix),
    };
    // The user may have corrected it already: then this is what is left to do.
    if let Some((text, next)) = waits {
        problem.text = Some(format!("{}. {text}", texts::SAVED_NOT_USED));
        problem.fix.splice(0..0, next);
    }
    Some(problem)
}

/// That saved settings are not in use yet: the sentence that says when they are, and the button for it.
pub(crate) fn not_in_use_yet(text: String, next: Option<Action>) -> Problem {
    Problem {
        tone: Tone::Neutral,
        title: texts::SAVED_NOT_USED.to_owned(),
        text: Some(text),
        fix: next.into_iter().collect(),
    }
}

/// `reason` without what stands before the device's own `address`, which the panel shows anyway:
/// `modbus tcp 10.0.0.9:502: the server closed the connection` says that the server closed it.
fn without_address<'a>(reason: &'a str, address: Option<&str>) -> &'a str {
    let Some((_, rest)) = address.and_then(|address| reason.split_once(address)) else {
        return reason;
    };
    let after_port = rest
        .strip_prefix(':')
        .map(|port| port.trim_start_matches(|digit: char| digit.is_ascii_digit()));
    [Some(rest), after_port]
        .into_iter()
        .flatten()
        .find_map(|rest| rest.strip_prefix(": "))
        .filter(|rest| !rest.trim().is_empty())
        .unwrap_or(reason)
}

/// The problem of the connection `item`, for which its project does not allow the address or port
/// `entry` yet (specification 49 §3): `list` is the list of `[runtime.sockets]` that lacks it. Only
/// a project that is `here` can be changed here.
pub(crate) fn not_allowed(
    list: &str,
    entry: &str,
    item: &ItemId,
    runtime: &ItemId,
    here: bool,
) -> Problem {
    let allow = Action {
        id: "allow".to_owned(),
        label: texts::ALLOW_IT.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Rust {
            action: "runtime.allow".to_owned(),
            payload: json!({
                "runtime": runtime.as_str(),
                "pane": format!("inspector:{}", item.as_str()),
                "list": list,
                "address": entry,
            }),
        },
    };
    Problem {
        tone: Tone::Error,
        title: texts::not_allowed(list, entry),
        text: Some(texts::only_what_is_allowed(list, here)),
        fix: here.then_some(allow).into_iter().collect(),
    }
}

/// Tells every runtime that has no problem of its own which of its devices need attention, and one
/// without such a device that it still runs earlier settings. A lost connection to another runtime, the
/// end of one of the lines `peers`, has no card, so that the runtime that needs it says it on its own.
pub(crate) fn devices_in_trouble(computers: &mut [Computer], peers: &[PeerWire]) {
    for runtime in computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        if runtime.wrong.is_none() {
            runtime.wrong = lost_partner(runtime, peers);
        }
        let stopped_by = stopped_by(runtime);
        match (&mut runtime.inspector.problem, stopped_by) {
            (Some(problem), Some((reason, device))) => {
                problem.text = Some(reason);
                problem.fix.push(device);
            }
            (Some(_), None) => {}
            (None, _) => {
                runtime.inspector.problem =
                    attention(runtime, peers).or_else(|| earlier_devices(runtime));
            }
        }
    }
}

/// The connections of `runtime` to other runtimes of the canvas: each ends at a card that says how that
/// runtime is, and nothing of the connection.
fn partners<'a>(
    runtime: &'a Runtime,
    peers: &'a [PeerWire],
) -> impl Iterator<Item = &'a Connection> {
    let mut connections = runtime.connections.iter();
    std::iter::from_fn(move || {
        connections.find(|connection| {
            let mut ends = peers.iter().flat_map(|peer| &peer.connections);
            ends.any(|end| *end == connection.id)
        })
    })
}

/// The connection to another runtime that needs attention, the worst one first.
fn lost_partner(runtime: &Runtime, peers: &[PeerWire]) -> Option<Wrong> {
    let lost: Vec<&Connection> = partners(runtime, peers)
        .filter(|connection| matches!(connection.state.tone, Tone::Error | Tone::Warning))
        .collect();
    let worst = lost
        .iter()
        .min_by_key(|connection| connection.state.tone != Tone::Error)?;
    Some(Wrong {
        text: texts::partner_lost(&worst.inspector.title, &worst.state.word, lost.len() - 1),
        tone: worst.state.tone,
    })
}

/// The device whose failure stopped the program, which the fault names by its address: what
/// happened, and the button that shows it.
pub(crate) fn stopped_by(runtime: &Runtime) -> Option<(String, Action)> {
    let problem = runtime.inspector.problem.as_ref()?;
    let fault = problem
        .text
        .as_deref()
        .filter(|_| problem.title == texts::PROGRAM_FAULT)?;
    let device = runtime
        .connections
        .iter()
        .filter(|device| device.state.tone == Tone::Error)
        .find(|device| {
            device
                .address
                .as_deref()
                .is_some_and(|address| fault.contains(address))
        })?;
    let why = device.inspector.problem.as_ref();
    let why = why.map(|problem| problem.title.as_str());
    let reason = texts::stopped_the_program(&device.inspector.title, why);
    Some((reason, show_device(&device.id)))
}

/// The button that goes to the device `item`.
fn show_device(item: &ItemId) -> Action {
    show(texts::SHOW, UiOp::Focus { item: item.clone() })
}

fn show(label: &str, ui: UiOp) -> Action {
    Action {
        id: "show".to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui { ui },
    }
}

/// That the program still runs devices as they were before the last change.
fn earlier_devices(runtime: &Runtime) -> Option<Problem> {
    let inspector = &runtime.inspector;
    let actions: Vec<Action> = inspector
        .primary
        .iter()
        .chain(&inspector.secondary)
        .cloned()
        .collect();
    runtime.restart_to_apply.then(|| Problem {
        tone: Tone::Neutral,
        title: texts::EARLIER_DEVICES.to_owned(),
        text: Some(texts::restart_for_them(&runtime.name)),
        fix: chosen(&actions, &["restart"]),
    })
}

/// One thing of a runtime that needs attention.
#[derive(Clone, Copy)]
struct Troubled<'a> {
    item: &'a ItemId,
    name: &'a str,
    protocol: &'a str,
    address: Option<&'a str>,
    tone: Tone,
    reason: Option<&'a str>,
}

/// What of a runtime needs attention: the one thing with its reason, or each with its own.
fn attention(runtime: &Runtime, peers: &[PeerWire]) -> Option<Problem> {
    let devices = runtime.branches.iter().flat_map(|branch| &branch.cards);
    let devices = devices.map(|card| Troubled {
        item: &card.item,
        name: &card.name,
        protocol: &card.protocol,
        address: card.address.as_deref(),
        tone: card.state.tone,
        reason: card.note.as_deref(),
    });
    let drawn = |item: &ItemId| {
        let mut cards = runtime.branches.iter().flat_map(|branch| &branch.cards);
        cards.any(|card| card.connection == *item)
    };
    let own = runtime.built_in.iter().chain(&runtime.services);
    // One that others share with it has a card of its own, which says it.
    let own = own.filter(|own| !drawn(&own.item));
    let own = own.map(|own| {
        let mut connections = runtime.connections.iter();
        let connection = connections.find(|connection| connection.id == own.item);
        let problem = connection.and_then(|connection| connection.inspector.problem.as_ref());
        Troubled {
            item: &own.item,
            name: &own.name,
            protocol: connection.map_or("", |connection| &connection.protocol),
            address: connection.and_then(|connection| connection.address.as_deref()),
            tone: own.state.tone,
            reason: problem.map(|problem| problem.title.as_str()),
        }
    });
    // The mesh stands on the card and is the end of a line too, and is told once.
    let on_the_card = |item: &ItemId| runtime.services.iter().any(|own| own.item == *item);
    let partners = partners(runtime, peers).filter(|connection| !on_the_card(&connection.id));
    let partners = partners.map(|connection| {
        let problem = connection.inspector.problem.as_ref();
        Troubled {
            item: &connection.id,
            name: &connection.inspector.title,
            protocol: &connection.protocol,
            address: connection.address.as_deref(),
            tone: connection.state.tone,
            reason: problem.map(|problem| problem.title.as_str()),
        }
    });
    let mut troubled: Vec<Troubled<'_>> = devices
        .chain(own)
        .chain(partners)
        .filter(|one| matches!(one.tone, Tone::Error | Tone::Warning))
        .collect();
    troubled.sort_by_key(|one| one.tone != Tone::Error);
    let Troubled {
        item,
        name,
        tone,
        reason,
        ..
    } = *troubled.first()?;
    let (title, text, fix) = if troubled.len() == 1 {
        (
            texts::needs_attention(name),
            reason.map(str::to_owned),
            show_device(item),
        )
    } else {
        // Two devices without a name are told apart by where they are.
        let named = |one: &Troubled<'_>| {
            let alike = troubled.iter().filter(|other| other.name == one.name);
            if alike.count() > 1 {
                cards::named_elsewhere(one.name, one.protocol, one.address)
            } else {
                one.name.to_owned()
            }
        };
        let each: Vec<(String, Option<&str>)> = troubled
            .iter()
            .map(|one| (named(one), one.reason))
            .collect();
        (
            texts::need_attention(troubled.len()),
            Some(texts::each_with_reason(&each)),
            show(texts::SHOW_ALL, UiOp::Open { pane: Pane::Issues }),
        )
    };
    Some(Problem {
        tone,
        title,
        text,
        fix: vec![fix],
    })
}

/// Leaves one main button in every panel: what helps with its problem, else the first step that it
/// offers. Two of them would not say what to do.
pub(crate) fn one_main_button(computers: &mut [Computer], devices: &mut [Device]) {
    for computer in computers {
        settle_emphasis(&mut computer.inspector);
        for runtime in &mut computer.runtimes {
            settle_emphasis(&mut runtime.inspector);
            for connection in &mut runtime.connections {
                settle_emphasis(&mut connection.inspector);
            }
        }
    }
    for device in devices {
        settle_emphasis(&mut device.inspector);
    }
}

fn settle_emphasis(inspector: &mut Inspector) {
    let fixes = inspector
        .problem
        .iter_mut()
        .flat_map(|problem| &mut problem.fix);
    let mut taken = false;
    for (at, action) in fixes.enumerate() {
        match (at, action.emphasis) {
            (0, Emphasis::Secondary) => action.emphasis = Emphasis::Primary,
            (1.., Emphasis::Primary) => action.emphasis = Emphasis::Secondary,
            _ => {}
        }
        taken = true;
    }
    for action in &mut inspector.primary {
        if action.emphasis == Emphasis::Primary {
            if taken {
                action.emphasis = Emphasis::Secondary;
            }
            taken = true;
        }
    }
}

/// The problem of a device of which the program uses no variable yet, with the way to `choose` them.
/// A runtime does not start with such a device while it is `refused`.
pub(crate) fn none_chosen(
    refused: bool,
    runtime: &str,
    runs: Option<bool>,
    choose: Action,
) -> Problem {
    let (tone, text) = if refused {
        let follows = texts::would_not_start(runtime, runs == Some(true));
        (Tone::Error, format!("{} {follows}", texts::CHOOSE_THEM))
    } else {
        (Tone::Neutral, texts::CHOOSE_THEM.to_owned())
    };
    Problem {
        tone,
        title: texts::NONE_CHOSEN.to_owned(),
        text: Some(text),
        fix: vec![choose],
    }
}
