//! What the panel of an item says first (specification 25 §5.12): what its state means here,
//! what is wrong, why and what helps, and the few facts that matter most.
//!
//! The title of a problem is what the runtime or the connection reported. Where that names no
//! cause, the text says what to check for this protocol; it never presents a guess as the cause.

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use trust_runtime::config::fleet_manifest::{FleetStartFailure, PortClash};

use super::refused;
use super::states::{self, Reported};
use super::status::RuntimeStatus;
use super::types::{
    Action, Computer, Emphasis, HostEffect, ItemId, Op, Pane, Pill, Problem, Runtime, Tile, Tone,
    UiOp,
};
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
/// it is, `silent_for` how long ago it last answered, and `actions` what its panel offers.
pub(crate) fn runtime_problem(
    trouble: Trouble,
    reason: Option<&str>,
    address: Option<&str>,
    silent_for: Option<Duration>,
    actions: &[Action],
) -> Problem {
    let reason = reason.map(str::trim).filter(|reason| !reason.is_empty());
    let (tone, title, text, fixes): (_, _, _, &[&str]) = match trouble {
        Trouble::TokenMissing => (
            Tone::Warning,
            texts::TOKEN_MISSING.to_owned(),
            Some(texts::TOKEN_WHERE.to_owned()),
            &["set_auth_token"],
        ),
        Trouble::TokenRejected => (
            Tone::Warning,
            texts::TOKEN_REJECTED.to_owned(),
            Some(texts::TOKEN_WHERE.to_owned()),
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
            label: texts::use_port(port.free),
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
        label: texts::SHOW.to_owned(),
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
        let faults = status.faults.unwrap_or_default();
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
                texts::good_signals(counts.good, bad),
                (bad > 0).then_some(Tone::Warning),
            ));
        }
    }
    tiles
}

/// What the state of a connection means here, in one sentence.
pub(crate) fn connection_about(reported: Reported<'_>, runtime: &str) -> Option<String> {
    let health = reported.health.trim().to_ascii_lowercase();
    if health == "disabled" {
        let of_program = states::is_socket(reported.protocol);
        let about = if of_program { texts::SWITCHED_OFF } else { texts::TURNED_OFF };
        return Some(about.to_owned());
    }
    if health == "closed" {
        return Some(texts::CLOSED.to_owned());
    }
    if states::left_out(reported) {
        return Some(texts::NOT_IN_THE_SIMULATOR.to_owned());
    }
    if health == "connecting" && states::is_service(reported.protocol) {
        return None;
    }
    let idle = matches!(
        health.as_str(),
        "configured_policy" | "configured" | "stopped" | "pending" | "unknown" | ""
    );
    (idle && reported.runs == Some(false)).then(|| texts::start_it(runtime))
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

/// The problem of a connection: the reason that its runtime reported, and what to check. A
/// connection whose runtime has not taken over its settings offers the restart.
pub(crate) fn connection_problem(
    reported: Reported<'_>,
    state: &Pill,
    evidence: Evidence,
    address: Option<&str>,
    runtime: &str,
    actions: &[Action],
) -> Option<Problem> {
    if states::waits_for_restart(reported) {
        return Some(Problem {
            tone: Tone::Neutral,
            title: texts::SAVED_NOT_USED.to_owned(),
            text: Some(texts::restart_it(runtime)),
            fix: chosen(actions, &["restart"]),
        });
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
            fix: chosen(actions, if channels { &["settings"] } else { &["test"] }),
        });
    }
    if !matches!(state.tone, Tone::Error | Tone::Warning) {
        return None;
    }
    Some(Problem {
        tone: state.tone,
        title: texts::sentence(without_address(&evidence.reason, address))
            .unwrap_or_else(|| texts::NO_REASON.to_owned()),
        text: evidence
            .check
            .or_else(|| texts::check(reported.protocol, address)),
        fix: chosen(actions, evidence.fix),
    })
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
/// without such a device that it still runs earlier settings.
pub(crate) fn devices_in_trouble(computers: &mut [Computer]) {
    for runtime in computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        let stopped_by = stopped_by(runtime);
        match (&mut runtime.inspector.problem, stopped_by) {
            (Some(problem), Some((reason, device))) => {
                problem.text = Some(reason);
                problem.fix.push(device);
            }
            (Some(_), None) => {}
            (None, _) => {
                runtime.inspector.problem = refused::runtime(runtime)
                    .or_else(|| attention(runtime))
                    .or_else(|| earlier_devices(runtime));
            }
        }
    }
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

/// The devices of a runtime that need attention: the one with its reason, or how many.
fn attention(runtime: &Runtime) -> Option<Problem> {
    let mut cards: Vec<_> = runtime
        .branches
        .iter()
        .flat_map(|branch| &branch.cards)
        .filter(|card| matches!(card.state.tone, Tone::Error | Tone::Warning))
        .collect();
    cards.sort_by_key(|card| card.state.tone != Tone::Error);
    let worst = cards.first()?;
    let (title, text, fix) = if cards.len() == 1 {
        (
            texts::needs_attention(&worst.name),
            worst.note.clone(),
            show_device(&worst.item),
        )
    } else {
        let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
        (
            texts::need_attention(cards.len()),
            Some(texts::first_names(&names)),
            show(texts::SHOW_ALL, UiOp::Open { pane: Pane::Issues }),
        )
    };
    Some(Problem {
        tone: worst.state.tone,
        title,
        text,
        fix: vec![fix],
    })
}
