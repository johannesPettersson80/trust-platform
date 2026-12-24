//! When a saved change is used, and the button that brings it about (specification 25 §5.9).
//!
//! One place answers it for every save of the canvas, so that a form, a choice of variables, a simulated
//! plant and the settings never tell the user different things about one runtime.

use std::path::Path;

use trust_runtime::config::read_at_launch;
use trust_runtime::deployment::brought_by_a_download;
use trust_runtime_client::project_files::read_endpoint_file;

use crate::address;
use crate::session::KnownRuntime;
use crate::settings::section;
use crate::texts::controller;
use crate::texts::settings as texts;
use crate::topology;
use crate::view::types::{Action, Runtime, RuntimeIcon};

/// What a save changes, as far as it decides when the change is used.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    /// The program has other variables from now on, so it has to be built again.
    pub program: bool,
    /// The settings of `runtime.toml` among it that the program does not simply start with.
    parts: Vec<Part>,
    /// Whether anything else changes: a device, or a setting that the program starts with.
    rest: bool,
}

/// A setting of `runtime.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    /// The heading that it stands under.
    under: String,
    /// Whether truST reads it only when it starts itself.
    at_launch: bool,
    /// Whether a download brings it.
    brought: bool,
}

impl Change {
    /// A change of a device, a plant or a client, which the program is started with.
    #[must_use]
    pub fn of_a_device() -> Self {
        Self {
            rest: true,
            ..Self::default()
        }
    }

    /// A change of what the runtime has for `protocol`: a device, or a service of `runtime.toml`.
    #[must_use]
    pub fn of(protocol: &str) -> Self {
        if topology::is_device(protocol) {
            return Self::of_a_device();
        }
        let mut change = Self::default();
        change.add_setting(&["runtime", section(protocol)], "");
        change
    }

    /// The same change, which gives the program other variables when `program` says so.
    #[must_use]
    pub fn with_variables(self, program: bool) -> Self {
        Self { program, ..self }
    }

    /// Adds a change of something that the program is started with.
    pub fn add_device(&mut self) {
        self.rest = true;
    }

    /// Adds a change of the setting at `path` of `runtime.toml`, which stands under the heading `under`.
    pub fn add_setting(&mut self, path: &[&str], under: &str) {
        let part = Part {
            under: under.to_owned(),
            at_launch: read_at_launch(path),
            brought: brought_by_a_download(path),
        };
        if part.brought && !part.at_launch {
            self.rest = true;
        } else if !self.parts.contains(&part) {
            self.parts.push(part);
        }
    }
}

/// Where a runtime has the files that a change was saved in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runs {
    /// VS Code starts it from the project here, so `Restart` starts truST anew.
    Here,
    /// It runs from the files of the project here, but something else started it.
    TheSameFiles,
    /// It has a copy of the project, which a download replaces.
    ACopy,
    /// It alone has the project, and wrote the change itself.
    Itself,
}

impl Runs {
    fn of(folder: Option<&Path>, runs_copy: bool, endpoint: Option<&str>) -> Self {
        match folder {
            None => Self::Itself,
            Some(_) if !runs_copy => Self::Here,
            Some(folder) if runs_from(folder, endpoint) => Self::TheSameFiles,
            Some(_) => Self::ACopy,
        }
    }
}

/// Who puts a saved change to use.
#[derive(Debug, Clone, PartialEq)]
pub enum InUse {
    /// A runtime.
    By(Box<User>),
    /// What a runtime has no part in: the same sentence, and the same button, for every change.
    Always(String, Option<Box<Action>>),
}

/// A runtime that uses a change.
#[derive(Debug, Clone, PartialEq)]
pub struct User {
    name: String,
    runs: Runs,
    /// Whether it can store a change of a device in its own files too.
    stores: bool,
    restart: Option<Action>,
    download: Option<Action>,
}

impl InUse {
    /// How `runtime` puts a change to use.
    #[must_use]
    pub fn of(runtime: &KnownRuntime) -> Self {
        let endpoint = runtime.control_endpoint.as_deref();
        let runs = Runs::of(runtime.folder.as_deref(), runtime.runs_copy, endpoint);
        Self::By(Box::new(User {
            name: runtime.name.clone(),
            runs,
            stores: runs == Runs::ACopy && !runtime.chip && runtime.answers,
            restart: runtime.step("restart"),
            download: download(runtime.actions.iter()),
        }))
    }

    /// How the runtime of `card` puts a change to use.
    #[must_use]
    pub(crate) fn of_card(card: &Runtime) -> Self {
        let runs = Runs::of(
            card.folder.as_deref(),
            card.runs_copy,
            card.control_endpoint.as_deref(),
        );
        let actions = || {
            card.inspector
                .primary
                .iter()
                .chain(&card.inspector.secondary)
        };
        let restart = actions().find(|action| action.id == "restart" && action.enabled);
        Self::By(Box::new(User {
            name: card.name.clone(),
            runs,
            stores: runs == Runs::ACopy && card.icon != RuntimeIcon::Chip && card.answers,
            restart: restart.cloned(),
            download: download(actions()),
        }))
    }

    /// What a `change` that was saved earlier still waits for, for the panel of what it is about. `stored`
    /// says whether the files of the runtime hold it. A program that stands still reads its own files at
    /// its next start, so that nothing waits there; and what belongs to the computer of a run target may
    /// differ for good.
    #[must_use]
    pub(crate) fn still_waits(
        &self,
        change: &Change,
        stored: bool,
        runs: bool,
    ) -> Option<(String, Option<Action>)> {
        let Self::By(user) = self else {
            return None;
        };
        let by_download = user.by_download(change, stored);
        let stays_there =
            user.runs == Runs::ACopy && by_download && !change.program && !change.rest;
        (!stays_there && (runs || by_download)).then(|| user.says(change, stored))
    }

    /// Whether the runtime has a copy of the project, which holds nothing of what stays on this computer.
    #[must_use]
    pub fn has_a_copy(&self) -> bool {
        matches!(self, Self::By(user) if user.runs == Runs::ACopy)
    }

    /// Whether the runtime takes `change` into its own files as soon as the project here has it.
    #[must_use]
    pub fn stores(&self, change: &Change) -> bool {
        matches!(self, Self::By(user) if user.stores && !change.program)
    }

    /// When `change` is used, and the button that brings it about. `stored` says whether a runtime that
    /// has a copy of the project took the change too.
    #[must_use]
    pub fn says(&self, change: &Change, stored: bool) -> (String, Option<Action>) {
        match self {
            Self::Always(text, next) => (text.clone(), next.as_deref().cloned()),
            Self::By(user) => user.says(change, stored),
        }
    }
}

impl User {
    fn by_download(&self, change: &Change, stored: bool) -> bool {
        match self.runs {
            Runs::Here | Runs::Itself => false,
            Runs::TheSameFiles => change.program,
            Runs::ACopy => change.program || !stored,
        }
    }

    fn says(&self, change: &Change, stored: bool) -> (String, Option<Action>) {
        let by_download = self.by_download(change, stored);
        let not_brought = self.runs == Runs::ACopy && by_download;
        // What neither of the two buttons brings about.
        let left: Vec<&str> = change
            .parts
            .iter()
            .filter(|part| match self.runs {
                Runs::Here => false,
                _ if not_brought => !part.brought,
                _ => part.at_launch,
            })
            .map(|part| part.under.as_str())
            .collect();
        let all_left =
            !left.is_empty() && !change.program && !change.rest && left.len() == change.parts.len();
        if all_left {
            let text = if not_brought {
                texts::stays_there(&self.name)
            } else {
                texts::after_launch(&self.name)
            };
            return (text, None);
        }
        let (mut text, next) = if by_download {
            (texts::after_download(&self.name), self.download.clone())
        } else if let Some(restart) = &self.restart {
            (texts::after_restart(&self.name), Some(restart.clone()))
        } else {
            (texts::at_start(&self.name), None)
        };
        if !left.is_empty() {
            let part = if not_brought {
                texts::part_stays_there(&left)
            } else {
                texts::part_after_launch(&left)
            };
            text = format!("{text} {part}");
        }
        (text, next)
    }
}

/// `Download` among the buttons of a runtime's card. While a program runs, `Online Change` stands in its
/// place, which changes the program alone (specification 25 §6.1): then it is grey and says so.
fn download<'a>(mut actions: impl Iterator<Item = &'a Action>) -> Option<Action> {
    let transfer = actions.find(|action| action.id == "transfer")?;
    let runs = transfer.label == controller::ONLINE_CHANGE
        || transfer.reason.as_deref() == Some(controller::DOWNLOAD_STOP_FIRST);
    if !runs {
        return Some(transfer.clone());
    }
    Some(Action {
        label: controller::DOWNLOAD.to_owned(),
        enabled: false,
        reason: Some(texts::STOP_TO_DOWNLOAD.to_owned()),
        confirm: None,
        ..transfer.clone()
    })
}

/// Whether the runtime at `endpoint` runs from the files in `folder`, as one does that somebody started
/// there in a terminal: a runtime notes in its project where it listens (specification 11 §6.8.0a).
#[must_use]
pub(crate) fn runs_from(folder: &Path, endpoint: Option<&str>) -> bool {
    endpoint
        .zip(read_endpoint_file(folder).ok().flatten())
        .is_some_and(|(endpoint, noted)| address::same_here(endpoint, &noted.endpoint))
}

#[cfg(test)]
#[path = "in_use_tests.rs"]
mod tests;
