//! A chip that gets truST at this moment, or on which that failed (specification 25 §5.12). It has no
//! runtime that the canvas could show yet, so it stands there as a frame of its own until it has one.

use super::chips;
use super::list::{self, ComputerCells};
use super::types::{
    Action, Computer, ComputerKind, Emphasis, HostEffect, HoverCard, Inspector, ItemId, Look, Op,
    Pill, Problem, Tone,
};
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

/// What the panel of an installation that failed offers.
pub(super) fn after_failure(install: &Installation, chip: &ChipInstall) -> Vec<Action> {
    let action = |id: &str, label: &str, emphasis: Emphasis, op: Op| Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis,
        confirm: None,
        op,
    };
    vec![
        action(
            "try_again",
            texts::TRY_AGAIN,
            Emphasis::Primary,
            forms::install_again(chip),
        ),
        action(
            "dismiss",
            texts::DISMISS,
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
    let caption = graph::joined(&[
        if heading == model { "" } else { &model },
        &place,
    ]);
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
        hover: HoverCard {
            title: heading.clone(),
            rows: Vec::new(),
        },
        inspector: Inspector {
            breadcrumb: graph::breadcrumb(graph::KIND_CHIP),
            kind: graph::KIND_CHIP.to_owned(),
            title: heading.clone(),
            health: Some(state.clone()),
            about: failure.is_none().then(|| install.step.clone()),
            problem: failure.map(|reason| Problem {
                tone: Tone::Error,
                title: computer_texts::INSTALL_FAILED.to_owned(),
                text: Some(reason.to_owned()),
                fix: after_failure(install, chip),
            }),
            tiles: Vec::new(),
            primary: Vec::new(),
            secondary: Vec::new(),
            sections: Vec::new(),
            edit: None,
            settings: false,
            activity: false,
        },
        id: ItemId(topology::encode(&[
            Some("installing"),
            Some(install.computer.as_str()),
        ])),
        kind: ComputerKind::Chip,
        here: false,
        short: caption.clone(),
        caption,
        platform: Some(graph::chip_platform(&model)),
        chip: Some(model),
        heading,
        reachability: state,
        look: Look::Normal,
        containers: Vec::new(),
        runtimes: Vec::new(),
        slot: None,
        route: None,
        dimmed: false,
        hidden: false,
    }
}
