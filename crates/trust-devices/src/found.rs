//! What stands around this computer and is not on the canvas yet (specification 25 §2 and §5.2): the
//! runtimes, computers, chips and devices that a search found, each as one card with one way to put it
//! on the canvas. Pure: what was found comes in, and nothing here searches, opens or writes anything.
//!
//! - `status`: how a search stands, whoever runs it.
//! - `thing`: what a found device is, in the words of whoever looks for it.
//! - `known`: which item of the canvas it is already.
//! - `ways`: what `Add` does with it; `usb`: the same for a chip on a USB cable.
//! - `shelf`: the cards, and when the shelf opens by itself; `options`: what can be chosen about searching,
//!   with `compare`, which holds the last search against the project.

mod compare;
mod known;
mod options;
mod shelf;
mod status;
mod thing;
pub(crate) mod usb;
mod ways;

#[cfg(test)]
pub(crate) mod samples;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::OnceLock;

use trust_runtime::control::host_board;
use trust_runtime::search::{FoundDevice, Identity};

use crate::inputs::Facts;
use crate::topology::{names_a_board, Announced, AnnouncedRuntime, Topology};
use crate::view::status::RuntimeStatus;
use crate::view::types::Computer;

pub(crate) use options::{by_default, options, reaches};
pub(crate) use shelf::{newly_shown, shelf, start_here};
pub(crate) use status::Status;

/// Where a search runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Origin {
    /// On this computer.
    #[default]
    Here,
    /// Inside a runtime of the canvas, which reaches networks and buses of its own.
    Runtime(String),
}

/// What was found around this computer, and what the user chose about it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Around {
    /// What this computer sees by itself: its USB, and the runtimes that announce themselves.
    pub(crate) here: Vec<FoundDevice>,
    /// This computer's own addresses.
    pub(crate) own: Vec<IpAddr>,
    /// What this computer is.
    pub(crate) this_computer: ThisComputer,
    /// The search that the user started.
    pub(crate) asked: Option<Asked>,
    /// What the user chose about searching.
    pub(crate) choices: Choices,
    /// The cards in the order in which they were first shown, so that none moves under the pointer.
    pub(crate) order: Vec<String>,
}

/// What a computer is.
#[derive(Debug, Clone, Default)]
pub(crate) struct ThisComputer {
    /// Its operating system, such as `linux`.
    pub(crate) os: String,
    /// Its processor, such as `aarch64`.
    pub(crate) arch: String,
    /// Its board or model, when that says anything.
    pub(crate) board: Option<String>,
}

impl ThisComputer {
    /// The computer that these tools run on, which needs no runtime on it that reports it. Its board stays the
    /// same, so it is read once.
    pub(crate) fn read() -> Self {
        static BOARD: OnceLock<Option<String>> = OnceLock::new();
        let board = BOARD.get_or_init(|| host_board().filter(|board| names_a_board(board)));
        Self {
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            board: board.clone(),
        }
    }
}

/// The search that the user started.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asked {
    /// Where it runs.
    pub(crate) origin: Origin,
    /// Whether it reads a fieldbus, which the user confirmed.
    pub(crate) fieldbus: bool,
    /// How it stands; without an answer yet it runs and has found nothing.
    pub(crate) status: Status,
    /// Why it could not run.
    pub(crate) error: Option<String>,
}

/// What the user chose about searching.
#[derive(Debug, Clone, Default)]
pub(crate) struct Choices {
    /// Where the next search of the options runs.
    pub(crate) origin: Origin,
    /// The kinds to search for; every kind while none was chosen.
    pub(crate) kinds: Option<Vec<String>>,
    /// The devices that the project ignores.
    pub(crate) ignored: std::collections::BTreeSet<String>,
    /// Whether they are shown nevertheless.
    pub(crate) show_ignored: bool,
    /// Whether the last search is compared with the project.
    pub(crate) compare: bool,
    /// Why the project's choices could not be read.
    pub(crate) error: Option<String>,
}

/// The canvas that the finds are compared with and added to.
#[derive(Clone, Copy)]
pub(crate) struct Canvas<'a> {
    /// What runs where.
    pub(crate) topology: &'a Topology,
    /// What the runtimes and VS Code say.
    pub(crate) facts: &'a Facts,
    /// The computers as they are drawn.
    pub(crate) computers: &'a [Computer],
}

/// The port of a web address such as `http://192.168.1.50:8080`.
fn port_of(address: &str) -> Option<u16> {
    let (_, port) = address.trim_end_matches('/').rsplit_once(':')?;
    port.parse().ok()
}

impl Around {
    /// The chip that is plugged into this computer at the serial port `port`, by its name in the chip files,
    /// when the numbers of its plug say which one it is.
    pub(crate) fn chip_at(&self, port: &str) -> Option<String> {
        let mut plugged = self
            .here
            .iter()
            .flat_map(|device| &device.finds)
            .filter_map(|find| match &find.identity {
                Identity::Usb(usb) => Some(usb),
                _ => None,
            });
        let usb = plugged.find(|usb| usb.ports.iter().any(|known| known == port))?;
        usb::chip(usb).map(|chip| chip.identity.name.clone())
    }

    /// The runtimes that announce themselves, with what tells the ones that the canvas shows: `statuses`
    /// is what the runtime at each control endpoint answered.
    #[must_use]
    pub(crate) fn announced(&self, statuses: &BTreeMap<String, RuntimeStatus>) -> Announced {
        // What a search inside a runtime sees at its own addresses is on that runtime's computer.
        let asked = self
            .asked
            .iter()
            .filter(|asked| asked.origin == Origin::Here)
            .flat_map(|asked| &asked.status.devices);
        let mut runtimes: Vec<AnnouncedRuntime> = Vec::new();
        for device in self.here.iter().chain(asked) {
            for find in &device.finds {
                let Identity::TrustRuntime(runtime) = &find.identity else {
                    continue;
                };
                let id = runtime.id.trim();
                if id.is_empty() || runtimes.iter().any(|known| known.id == id) {
                    continue;
                }
                runtimes.push(AnnouncedRuntime {
                    id: id.to_owned(),
                    name: thing::text(&runtime.name).unwrap_or_default(),
                    endpoint: runtime.control.clone(),
                    addresses: device.addresses.clone(),
                    web: runtime.web.as_deref().and_then(port_of),
                });
            }
        }
        Announced {
            own: self.own.clone(),
            runtimes,
            reported: statuses
                .iter()
                .filter_map(|(endpoint, status)| {
                    Some((endpoint.clone(), status.runtime_id.clone()?))
                })
                .collect(),
        }
    }
}
