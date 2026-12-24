//! A panel's session: what it gathered, the newest request it has seen, and when it
//! was last used. A session that stays idle for longer than ten minutes is closed. It also keeps
//! what the last view showed of each runtime, which the actions of the panel resolve their target
//! from.
//!
//! - `runtimes`: what the last view showed of each runtime, and the catalog it serves.

mod runtimes;

pub(crate) use runtimes::fingerprint;
pub use runtimes::{KnownChip, KnownConnection, KnownRuntime};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::browse::BrowseCache;
use crate::gather::{Cache, Gathered};
use crate::request::{HostFacts, Token};
use crate::texts::settings as texts;
use crate::undo::UndoStep;
use crate::view::types::{DevicesView, OperationDone};

/// How long a session may stay idle before it is closed.
pub const IDLE_EXPIRY: Duration = Duration::from_mins(10);

/// One panel's session.
#[derive(Debug)]
pub struct Session {
    cache: Cache,
    newest_seq: Option<u64>,
    last_used: Instant,
    operations: Operations,
    /// What the last view showed of each runtime, in the order the view showed them.
    runtimes: Vec<KnownRuntime>,
    /// The chips of the last view that keep settings of their own.
    chips: Vec<KnownChip>,
    /// The tokens of the projects' own files, with which the panel reaches their runtimes, by
    /// control endpoint.
    tokens: Vec<(String, Token)>,
    /// The open project's folder, which the offline browse reads.
    project: Option<PathBuf>,
    /// The browse answers, filled by the background runs.
    browse: BrowseCache,
    /// What the last saved change replaced, which `Undo` puts back (specification 25 §5.9).
    undo: Option<UndoStep>,
    /// The change that an action on this copy of the session took back.
    undone: Option<u64>,
}

/// The slow actions a session started, and the results that a later request delivers.
#[derive(Debug, Default)]
struct Operations {
    /// How many operations the session has started.
    started: u64,
    /// The finished results not yet delivered, in the order they finished.
    done: Vec<OperationDone>,
    /// The identity that the next operation takes, when the engine reserved it for an action that
    /// runs on a copy of this session.
    reserved: Option<String>,
}

impl Session {
    fn new(now: Instant) -> Self {
        Self {
            cache: Cache::default(),
            newest_seq: None,
            last_used: now,
            operations: Operations::default(),
            runtimes: Vec::new(),
            chips: Vec::new(),
            tokens: Vec::new(),
            project: None,
            browse: BrowseCache::default(),
            undo: None,
            undone: None,
        }
    }

    /// Keeps what `view` showed of each runtime, so that a later action resolves the runtime it
    /// writes to from what the panel last showed, never from a fact the extension sent (design
    /// §4.3 B7; specification 25 §5.14). `gathered` is the gather that the view was projected
    /// from, which also tells each runtime's served catalog; the view does not carry it.
    pub fn remember(&mut self, gathered: &Gathered, view: &DevicesView) {
        self.project.clone_from(&gathered.project.chosen);
        self.runtimes = view
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .map(|runtime| KnownRuntime::of(gathered, runtime))
            .collect();
        self.chips = view.computers.iter().filter_map(KnownChip::of).collect();
        self.tokens = gathered
            .targets
            .iter()
            .filter_map(|report| {
                let token = report
                    .live
                    .token
                    .as_ref()
                    .or(report.target.token.as_ref())?;
                Some((report.target.endpoint.trim().to_owned(), token.clone()))
            })
            .collect();
    }

    /// What VS Code knows, with the tokens that the panel found in the projects' own files, so that
    /// each request reaches a runtime with the token with which the panel reads it.
    pub(crate) fn facts(&self, host: &HostFacts) -> HostFacts {
        let mut facts = host.clone();
        for (endpoint, token) in &self.tokens {
            facts.learn(endpoint, token);
        }
        facts
    }

    /// The open project's folder, as the last view gathered it: the offline
    /// browse reads a stopped project's files through it.
    #[must_use]
    pub(crate) fn project_folder(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    /// The browse answers of this session, filled by the background runs.
    #[must_use]
    pub(crate) fn browse(&self) -> &BrowseCache {
        &self.browse
    }

    /// Whether a browse run of this session is still out, so a test can wait for the next poll.
    #[cfg(test)]
    pub(crate) fn browse_asking(&self) -> bool {
        self.browse.asking()
    }

    /// The runtime that the last view showed under the item ID `id`; `None` when the session has
    /// shown no view yet or the view showed no such runtime.
    #[must_use]
    pub fn runtime(&self, id: &str) -> Option<&KnownRuntime> {
        self.runtimes
            .iter()
            .find(|runtime| runtime.id.as_str() == id)
    }

    /// The chip whose frame the last view showed under the item ID `id`, once its runtime answers.
    #[must_use]
    pub fn chip(&self, id: &str) -> Option<&KnownChip> {
        self.chips.iter().find(|chip| chip.id.as_str() == id)
    }

    /// The chip that the last view showed as the runtime with the item ID `runtime`.
    #[must_use]
    pub fn chip_of(&self, runtime: &str) -> Option<&KnownChip> {
        self.chips
            .iter()
            .find(|chip| chip.runtime.as_str() == runtime)
    }

    /// Every runtime that the last view showed, in the order it showed them.
    #[must_use]
    pub fn runtimes(&self) -> &[KnownRuntime] {
        &self.runtimes
    }

    /// Records a request with the number `seq`. Returns whether it is newer than every request
    /// seen before; an older one is answered from the cache, without a gather.
    pub fn accept(&mut self, seq: u64) -> bool {
        let newest = self.newest_seq.is_none_or(|newest| seq > newest);
        if newest {
            self.newest_seq = Some(seq);
        }
        newest
    }

    /// What the session gathered.
    pub fn cache_mut(&mut self) -> &mut Cache {
        &mut self.cache
    }

    /// Starts a slow action and returns its identity, such as `op-7`. The identity the engine
    /// reserved for this action's copy of the session is the one returned.
    #[must_use]
    pub fn begin_operation(&mut self) -> String {
        if let Some(reserved) = self.operations.reserved.take() {
            return reserved;
        }
        self.operations.started += 1;
        format!("op-{}", self.operations.started)
    }

    /// A copy of this session for an action that runs on a thread of its own: the
    /// runtimes, the project and the browse answers that the last view showed, with `operation` as
    /// the identity of the action's result. The copy holds no lock of the panel, so the panel's
    /// views answer while the action runs. What the copy queues comes back with `absorb_action`.
    #[must_use]
    pub(crate) fn action_copy(&self, operation: String) -> Self {
        Self {
            cache: Cache::default(),
            newest_seq: self.newest_seq,
            last_used: self.last_used,
            operations: Operations {
                started: self.operations.started,
                done: Vec::new(),
                reserved: Some(operation),
            },
            runtimes: self.runtimes.clone(),
            chips: self.chips.clone(),
            tokens: self.tokens.clone(),
            project: self.project.clone(),
            browse: self.browse.clone(),
            undo: self.undo.clone(),
            undone: None,
        }
    }

    /// Keeps what an action queued on its copy of this session.
    pub(crate) fn absorb_action(&mut self, action: &mut Self) {
        self.operations.done.append(&mut action.operations.done);
        let number = |undo: &Option<UndoStep>| undo.as_ref().map(UndoStep::number);
        if number(&self.undo) == action.undone {
            self.undo = None;
        }
        // A slow action can end after a later change was saved: that one stays the last.
        if number(&action.undo) > number(&self.undo) {
            self.undo = action.undo.take();
        }
    }

    /// Keeps what a saved change replaced; the change before it can no longer be undone.
    pub(crate) fn keep_undo(&mut self, step: UndoStep) {
        self.undo = Some(step);
    }

    /// What the saved change with the number `change` replaced, handed out once.
    ///
    /// # Errors
    ///
    /// Nothing is left to undo, or another change was saved after it.
    pub(crate) fn take_undo(&mut self, change: Option<u64>) -> Result<UndoStep, &'static str> {
        let last = self.undo.as_ref().ok_or(texts::NOTHING_TO_UNDO)?.number();
        if change != Some(last) {
            return Err(texts::NOT_THE_LAST);
        }
        self.undone = change;
        self.undo.take().ok_or(texts::NOTHING_TO_UNDO)
    }

    /// Keeps the result of a finished operation until the next request delivers it.
    pub fn complete_operation(&mut self, done: OperationDone) {
        self.operations.done.push(done);
    }

    /// The finished operations, delivered exactly once: the caller shows each and it is
    /// forgotten.
    #[must_use]
    pub fn take_operations_done(&mut self) -> Vec<OperationDone> {
        std::mem::take(&mut self.operations.done)
    }
}

/// The open sessions.
#[derive(Debug, Default)]
pub struct Sessions {
    open: HashMap<String, Session>,
}

impl Sessions {
    /// The session `id`, opened when it is new and marked as used at `now`. Every session idle
    /// for longer than `IDLE_EXPIRY` is closed first.
    pub fn session(&mut self, id: &str, now: Instant) -> &mut Session {
        self.open
            .retain(|_, session| now.saturating_duration_since(session.last_used) <= IDLE_EXPIRY);
        let session = self
            .open
            .entry(id.to_string())
            .or_insert_with(|| Session::new(now));
        session.last_used = now;
        session
    }

    /// Every runtime that the last view of an open session showed.
    pub fn runtimes(&self) -> impl Iterator<Item = &KnownRuntime> {
        self.open.values().flat_map(Session::runtimes)
    }

    /// Closes the session `id`, as `trust-lsp.devicesClose` does. Returns whether it was open.
    pub fn close(&mut self, id: &str) -> bool {
        self.open.remove(id).is_some()
    }

    /// Whether the session `id` is open.
    #[must_use]
    pub fn is_open(&self, id: &str) -> bool {
        self.open.contains_key(id)
    }
}

#[cfg(test)]
mod tests;
