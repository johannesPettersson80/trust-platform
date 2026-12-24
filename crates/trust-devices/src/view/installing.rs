//! A chip that gets truST at this moment, or on which that failed (specification 25 §5.12). It has no
//! runtime that the canvas could show yet, so it stands there as a frame of its own until it has one.

use trust_runtime::computer_install::facts::other_system;

use super::chips;
use super::computers::row;
use super::list::{self, ComputerCells};
use super::slots::{self, Site};
use super::types::{
    Action, Computer, ComputerKind, Emphasis, HostEffect, Inspector, ItemId, Op, Pill, Problem,
    Runtime, Section, Tone, Vacancy, Wrong,
};
use crate::actions::runtimes::guide;
use crate::inputs::Facts;
use crate::panes::forms;
use crate::request::{ChipInstall, Installation};
use crate::texts::chips as texts;
use crate::texts::computers as computer_texts;
use crate::texts::graph;
use crate::topology::{self, Topology};

/// The chips of the installations that no runtime on the canvas stands for.
pub(super) fn frames(topology: &Topology, facts: &Facts) -> Vec<Computer> {
    facts
        .installs
        .iter()
        .filter_map(|install| Some((install, install.chip.as_ref()?)))
        .filter(|(_, chip)| !topology.hosts.iter().any(|host| is_on(chip, host)))
        .map(|(install, chip)| frame(install, chip))
        .collect()
}

/// Whether truST is being installed on the chip that `host` is: one of its runtimes is reached over the
/// port of the installation.
pub(super) fn is_on(chip: &ChipInstall, host: &topology::Host) -> bool {
    let Some(port) = &chip.port else {
        return false;
    };
    host.all_runtimes()
        .filter_map(|runtime| runtime.control_endpoint.as_deref())
        .filter_map(|endpoint| endpoint.trim().strip_prefix("serial://"))
        .any(|at| at == port)
}

/// Tells the only runtime of a computer what happens there: `state` with its `step` while truST is being
/// installed, or the `problem` of an installation that failed. Nothing else can be done meanwhile.
pub(super) fn tell(
    card: &mut Runtime,
    state: &Pill,
    step: Option<&String>,
    problem: Option<&Problem>,
) {
    if let Some(step) = step {
        card.state = state.clone();
        card.inspector.health = Some(state.clone());
        card.inspector.about = Some(step.clone());
        card.inspector.problem = None;
        card.inspector.primary.clear();
        card.next = None;
    } else if let Some(problem) = problem {
        card.wrong = Some(Wrong {
            text: problem.title.clone(),
            tone: problem.tone,
        });
        card.inspector.problem = Some(problem.clone());
    }
}

/// Whether an installation failed because the computer runs Windows or macOS, where trying again changes
/// nothing: truST is installed on that computer itself.
fn needs_the_guide(install: &Installation) -> bool {
    let said = install.failure.as_deref().unwrap_or_default();
    ["Windows", "Darwin"]
        .iter()
        .any(|system| said.contains(&other_system(system)))
}

/// What the panel of an installation that failed offers.
pub(super) fn after_failure(install: &Installation) -> Vec<Action> {
    let action = |id: &str, label: &str, emphasis: Emphasis, op: Op| Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op,
    };
    let again = if needs_the_guide(install) {
        Action {
            emphasis: Emphasis::Primary,
            ..guide()
        }
    } else {
        action(
            "try_again",
            texts::TRY_AGAIN,
            Emphasis::Primary,
            match &install.chip {
                Some(chip) => forms::install_again(chip),
                None => forms::install_there(&install.computer, None),
            },
        )
    };
    vec![
        again,
        // The place of a chip goes with it. A computer stays, and only what was said about it goes.
        action(
            "dismiss",
            if install.chip.is_some() {
                texts::DISMISS
            } else {
                computer_texts::CLOSE
            },
            Emphasis::Secondary,
            Op::Host {
                effect: HostEffect::ForgetInstallation {
                    computer: install.computer.clone(),
                },
            },
        ),
    ]
}

fn frame(install: &Installation, chip: &ChipInstall) -> Computer {
    let model = chips::model(&chip.chip).unwrap_or_else(|| chip.chip.clone());
    let heading = chip.name.clone().unwrap_or_else(|| model.clone());
    let place = chip
        .port
        .as_deref()
        .map_or_else(|| texts::ON_USB.to_owned(), texts::at_port);
    let failure = install.failure.as_deref();
    let (word, tone) = match failure {
        None => (computer_texts::INSTALLING, Tone::Neutral),
        Some(_) => (computer_texts::NOT_INSTALLED, Tone::Error),
    };
    let state = Pill {
        word: word.to_owned(),
        tone,
        live: failure.is_none(),
    };
    let board = if heading == model {
        graph::KIND_CHIP.to_owned()
    } else {
        model.clone()
    };
    let problem = failure.map(|reason| Problem {
        tone: Tone::Error,
        title: computer_texts::INSTALL_FAILED.to_owned(),
        text: Some(reason.to_owned()),
        fix: after_failure(install),
    });
    let busy = failure.is_none().then_some(computer_texts::BEING_INSTALLED);
    let add = Action {
        op: forms::install_again(chip),
        ..slots::add_runtime(&Site::Unknown, busy)
    };
    Computer {
        list: list::computer_cells(&ComputerCells {
            chip: true,
            name: &heading,
            state: word,
            address: Some(&place),
            platform: Some(&model),
            network: None,
            last_seen: None,
            host_name: None,
        }),
        inspector: Inspector {
            kind: graph::KIND_CHIP.to_owned(),
            title: heading.clone(),
            health: Some(state.clone()),
            about: failure.is_none().then(|| install.step.clone()),
            problem: problem.clone(),
            tiles: Vec::new(),
            primary: vec![add.clone()],
            secondary: Vec::new(),
            sections: vec![Section {
                heading: None,
                rows: vec![
                    row(graph::ROW_ADDRESS, place.as_str()),
                    row(graph::ROW_BOARD, model.as_str()),
                ],
            }],
            settings: false,
            activity: false,
        },
        id: ItemId(topology::encode(&[
            Some("installing"),
            Some(install.computer.as_str()),
        ])),
        kind: ComputerKind::Chip,
        here: false,
        caption: vec![computer_texts::USB_SERIAL.to_owned(), board],
        add,
        vacancy: Some(Vacancy {
            state: state.clone(),
            text: Some(failure.unwrap_or(&install.step).to_owned()).filter(|text| !text.is_empty()),
            next: problem.and_then(|problem| problem.fix.into_iter().next()),
        }),
        platform: Some(graph::chip_platform(&model)),
        chip: Some(model),
        heading,
        reachability: state,
        runtimes: Vec::new(),
        dimmed: false,
        hidden: false,
    }
}
