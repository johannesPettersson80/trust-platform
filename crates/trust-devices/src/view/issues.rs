//! The issues, the banner and the summary strip (specification 25 §5.10 and §5.11).
//!
//! - Every fault and warning is in the issues list once, grouped by its item, with its reason, with
//!   `Show`, and with what helps where something does. They are the problems that the items' own
//!   panels show, in the same words. A runtime whose device fails raises nothing of its own, also
//!   when that stopped its program: the device's issue is the one. A change that waits for a restart is in the list as information.
//! - A report that cannot be read is a fault of the item it names, or of no item.
//! - The banner is only for what keeps the canvas from showing the project: a file of it that
//!   cannot be read, or a runtime whose report cannot. A runtime that is stopped is no news.
//! - The summary strip says how many runtimes run, and counts the faults and warnings.

use std::collections::BTreeMap;

use super::story as story_of;
use super::types::{
    Action, Banner, Computer, Device, DeviceKind, Emphasis, HostEffect, Issue, IssueGroup, Issues,
    IssuesButton, ItemId, Op, Pane, Pill, Problem, Runtime, RuntimeIcon, Severity, Summary, Tone,
    UiOp,
};
use crate::inputs::Facts;
use crate::texts::graph;
use crate::texts::issues as texts;
use crate::texts::story;
use crate::topology::{Topology, TopologyIssue};

/// One issue with the item it belongs to.
struct Raised {
    item: Option<ItemId>,
    name: String,
    issue: Issue,
}

/// How severe a problem of this tone is.
fn severity_of(tone: Tone) -> Severity {
    match tone {
        Tone::Error => Severity::Error,
        Tone::Warning => Severity::Warning,
        Tone::Ok | Tone::Neutral | Tone::Muted => Severity::Info,
    }
}

/// The word and tone of an issue's severity (specification 25 §5.11): `Fault` for a fault,
/// `Warning` for a warning, `Info` for information.
fn severity_label(severity: Severity) -> (&'static str, Tone) {
    match severity {
        Severity::Error => (graph::FAULT, Tone::Error),
        Severity::Warning => (texts::WARNING, Tone::Warning),
        Severity::Info => (texts::INFO, Tone::Neutral),
    }
}

fn action(id: &str, label: &str, emphasis: Emphasis, op: Op) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op,
    }
}

fn host(effect: HostEffect) -> Op {
    Op::Host { effect }
}

fn show(item: &ItemId) -> Action {
    action(
        "show",
        texts::SHOW,
        Emphasis::Secondary,
        Op::Ui {
            ui: UiOp::Focus { item: item.clone() },
        },
    )
}

fn retry() -> Action {
    action(
        "retry",
        texts::RETRY,
        Emphasis::Primary,
        host(HostEffect::StartSimulator),
    )
}

/// An issue of `item`, with `Show`.
fn raised(
    item: Option<&ItemId>,
    name: &str,
    id: String,
    severity: Severity,
    (text, detail): (String, Option<String>),
    recovery: Option<Action>,
) -> Raised {
    let (word, tone) = severity_label(severity);
    Raised {
        item: item.cloned(),
        name: name.to_owned(),
        issue: Issue {
            id,
            severity,
            severity_word: word.to_owned(),
            severity_tone: tone,
            text,
            detail,
            show: item.map(show),
            recovery,
        },
    }
}

/// What the runtimes' reports and the project's files raise, by the item they name.
struct Reports<'a> {
    by_item: BTreeMap<&'a str, Vec<(usize, &'a TopologyIssue)>>,
}

impl<'a> Reports<'a> {
    fn new(issues: &'a [TopologyIssue]) -> Self {
        let mut by_item: BTreeMap<&str, Vec<(usize, &TopologyIssue)>> = BTreeMap::new();
        for (index, issue) in issues.iter().enumerate() {
            if let Some(item) = issue.item.as_deref() {
                by_item.entry(item).or_default().push((index, issue));
            }
        }
        Self { by_item }
    }

    /// The report issues of `item`, which it then no longer holds.
    fn take(&mut self, item: &ItemId, name: &str, into: &mut Vec<Raised>) {
        for (index, issue) in self.by_item.remove(item.as_str()).unwrap_or_default() {
            into.push(raised(
                Some(item),
                name,
                format!("report:{index}"),
                Severity::Error,
                (issue.text.clone(), None),
                None,
            ));
        }
    }
}

/// Every fault and warning, grouped by item in the order of the canvas; the issues of no item
/// shown come first (specification 25 §5.11).
pub(crate) fn issues(
    topology: &Topology,
    facts: &Facts,
    computers: &[Computer],
    devices: &[Device],
) -> Issues {
    let mut reports = Reports::new(&topology.issues);
    let mut raised_issues = Vec::new();
    for computer in computers {
        raised_issues.extend(own_issue(computer));
        for card in &computer.runtimes {
            of_runtime(card, devices, &mut reports, &mut raised_issues);
        }
    }
    for device in devices
        .iter()
        .filter(|device| device.kind != DeviceKind::SubDevice)
    {
        reports.take(&device.id, &device.name, &mut raised_issues);
    }
    let mut general = general_issues(topology, facts, computers);
    general.extend(
        reports
            .by_item
            .into_values()
            .flatten()
            .map(|(index, issue)| report_issue(index, issue)),
    );
    general.extend(raised_issues);
    grouped(general)
}

/// What is wrong on a computer itself: truST could not be installed there. The card of a chip's runtime says that too,
/// and then the issue is the card's.
fn own_issue(computer: &Computer) -> Option<Raised> {
    let problem = computer.inspector.problem.as_ref();
    let told = |card: &Runtime| card.inspector.problem.as_ref() == problem;
    problem_of(
        &computer.id,
        &computer.heading,
        problem.filter(|_| !computer.runtimes.iter().any(told)),
    )
}

/// What is wrong with a runtime and with everything that it reaches.
fn of_runtime(
    card: &Runtime,
    devices: &[Device],
    reports: &mut Reports<'_>,
    into: &mut Vec<Raised>,
) {
    reports.take(&card.id, &card.name, into);
    let own = card.inspector.problem.as_ref();
    let own = own.filter(|_| story_of::stopped_by(card).is_none());
    into.extend(problem_of(&card.id, &card.name, own));
    for connection in &card.connections {
        reports.take(&connection.id, &connection.name, into);
        let name = &connection.inspector.title;
        into.extend(problem_of(
            &connection.id,
            name,
            connection.inspector.problem.as_ref(),
        ));
        into.extend(
            devices
                .iter()
                // What is wrong with the bus is no problem of each terminal.
                .filter(|device| {
                    device.kind == DeviceKind::SubDevice
                        && connection.subdevices.contains(&device.id)
                        && device.inspector.problem != connection.inspector.problem
                })
                .filter_map(device_issue),
        );
    }
}

/// The issue of an item with a problem of its own, in the words of its panel.
fn problem_of(item: &ItemId, name: &str, problem: Option<&Problem>) -> Option<Raised> {
    let problem = problem?;
    Some(raised(
        Some(item),
        name,
        format!("item:{}", item.as_str()),
        severity_of(problem.tone),
        (problem.title.clone(), problem.text.clone()),
        problem.fix.first().cloned(),
    ))
}

/// The issue of a device on a fieldbus that reports a fault or a warning.
fn device_issue(device: &Device) -> Option<Raised> {
    let state = device
        .status
        .as_ref()
        .filter(|state| matches!(state.tone, Tone::Error | Tone::Warning))?;
    Some(raised(
        Some(&device.id),
        &device.name,
        format!("item:{}", device.id.as_str()),
        severity_of(state.tone),
        (
            device
                .detail
                .as_deref()
                .and_then(story::sentence)
                .unwrap_or_else(|| state.word.clone()),
            None,
        ),
        None,
    ))
}

/// The issue of a report that names no item that is shown.
fn report_issue(index: usize, issue: &TopologyIssue) -> Raised {
    raised(
        None,
        texts::GENERAL,
        format!("report:{index}"),
        Severity::Error,
        (issue.text.clone(), None),
        None,
    )
}

/// The issues of no item: the reports that name none, and the simulator's failed start while no
/// card shows the simulator.
fn general_issues(topology: &Topology, facts: &Facts, computers: &[Computer]) -> Vec<Raised> {
    let mut general: Vec<Raised> = topology
        .issues
        .iter()
        .enumerate()
        .filter(|(_, issue)| issue.item.is_none())
        .map(|(index, issue)| report_issue(index, issue))
        .collect();
    let simulator_card = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .any(|card| card.icon == RuntimeIcon::Simulator);
    if let Some(failure) = facts.simulator_failure.as_deref()
        && !simulator_card
    {
        general.push(raised(
            None,
            texts::GENERAL,
            "runtime:simulator".to_owned(),
            Severity::Error,
            (
                texts::SIMULATOR_FAILED.to_owned(),
                Some(failure.trim().to_owned()),
            ),
            Some(retry()),
        ));
    }
    general
}

/// The issues grouped by item, each group where its first issue is.
fn grouped(raised_issues: Vec<Raised>) -> Issues {
    let faults = raised_issues
        .iter()
        .filter(|raised| raised.issue.severity == Severity::Error)
        .count();
    let warnings = raised_issues
        .iter()
        .filter(|raised| raised.issue.severity == Severity::Warning)
        .count();
    let mut groups: Vec<IssueGroup> = Vec::new();
    for Raised { item, name, issue } in raised_issues {
        match groups.iter_mut().find(|group| group.item == item) {
            Some(group) => group.issues.push(issue),
            None => groups.push(IssueGroup {
                item,
                item_name: name,
                issues: vec![issue],
            }),
        }
    }
    let count = faults + warnings;
    Issues {
        button: IssuesButton {
            text: if count == 0 {
                texts::NO_ISSUES.to_owned()
            } else {
                texts::issue_count(count)
            },
            tone: if faults > 0 {
                Tone::Error
            } else if warnings > 0 {
                Tone::Warning
            } else {
                Tone::Neutral
            },
            faults: count_u32(faults),
            warnings: count_u32(warnings),
        },
        groups,
    }
}

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The summary strip (specification 25 §5.11): how many runtimes run or start, and the faults and
/// warnings of the issues list.
pub(crate) fn summary(computers: &[Computer], running: usize, issues: &Issues) -> Summary {
    let runtimes: Vec<&Runtime> = computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .collect();
    let connections = runtimes
        .iter()
        .flat_map(|runtime| &runtime.connections)
        .filter(|connection| !connection.hidden)
        .count();
    let starts = |runtime: &&&Runtime| {
        [
            graph::STARTING,
            graph::RESTARTING,
            graph::PREPARING_COMPILER,
        ]
        .contains(&runtime.state.word.as_str())
    };
    let starting = runtimes.iter().filter(starts).count();
    let faults = issues.button.faults;
    let warnings = issues.button.warnings;
    let counted = [
        (faults > 0).then(|| texts::faults(faults)),
        (warnings > 0).then(|| texts::warnings(warnings)),
    ];
    let counted: Vec<&str> = counted.iter().flatten().map(String::as_str).collect();
    let problems = if counted.is_empty() {
        texts::NO_ISSUES.to_owned()
    } else {
        graph::joined(&counted)
    };
    Summary {
        text: texts::summary(runtimes.len(), running, starting),
        computers: count_u32(computers.len()),
        runtimes: count_u32(runtimes.len()),
        connections: count_u32(connections),
        running: count_u32(running),
        faults,
        warnings,
        problems: Pill {
            word: problems,
            tone: issues.button.tone,
            live: false,
        },
        open_issues: action(
            "open_issues",
            graph::OPEN_ISSUES,
            Emphasis::Quiet,
            Op::Ui {
                ui: UiOp::Open { pane: Pane::Issues },
            },
        ),
    }
}

/// The banner (specification 25 §5.10 and §5.16): what keeps the canvas from showing the whole
/// project, with the reason. Nothing else is worth a line across the canvas.
pub(crate) fn banner(topology: &Topology) -> Option<Banner> {
    let unread = |project: bool| {
        topology
            .issues
            .iter()
            .filter(|issue| issue.item.is_none() && issue.project == project)
            .map(|issue| issue.text.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let text = [unread(true), unread(false)]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    (!text.is_empty()).then(|| Banner {
        tone: Tone::Error,
        text,
        actions: Vec::new(),
    })
}
