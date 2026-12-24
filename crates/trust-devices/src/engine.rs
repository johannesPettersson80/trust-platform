//! The panel engine that the `trust-lsp.devices*` commands answer through: one
//! panel per open session, the gather, action and search work that runs on threads of its own, and
//! the results of slow actions that a later view delivers. Every request answers from what its
//! panel holds, so a language-server request, of which tower-lsp serves four at a time, is never
//! held while a target is asked.
//!
//! - `DevicesEngine::view` projects the gather the panel already has at once, starts the next
//!   gather in the background, and answers the first view of a panel with the loading shell.
//! - `DevicesEngine::act_with` performs the action a view offered on a thread of its own, on a copy
//!   of the panel's session. An action that is not done within `ANSWER_WAIT` answers `pending`, and
//!   its result is reported exactly once, in the `operations_done` of a later view.
//! - `DevicesEngine::browse` answers a loading browse view first and the tree in a later poll.
//! - `DevicesEngine::search` starts and ends the search of a panel, on this computer or inside a
//!   runtime, and keeps what the user chooses about it; every view says how it stands. `looks` is what
//!   this computer sees without one.
//! - `DevicesEngine::close` ends a session and the searches it started; a session that stays idle
//!   for [`IDLE_EXPIRY`](crate::session::IDLE_EXPIRY) is closed the same way.
//!
//! The engine adds no rule of its own to the panel: the view is [`project`](crate::view::project),
//! the actions are [`act_with`](crate::actions::act_with), the browse pane is
//! [`open`](crate::browse::open) and the search is
//! [`SearchRegistry`](trust_runtime::search::SearchRegistry). This module is the transport of the
//! process: what is asked, when, on which thread, and what each reply holds.

mod handoff;
mod looks;
mod moves;
mod search;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod starts_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod token_tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{json, Value};
use trust_runtime::config::fleet_manifest::FleetStartFailure;
use trust_runtime::search::SearchRegistry;

use self::handoff::Handoff;
use crate::actions::{self, Fleet, SystemFleet};
use crate::browse;
use crate::found::{self, Around, Choices, ThisComputer};
use crate::gather::{gather, Budget, Cache, Gathered, Plants, ProjectInputs};
use crate::plants::{self, PlantRequest};
use crate::request::{ActRequest, BrowseRequest, FailedStart, GatherMode, HostFacts, ViewRequest};
use crate::session::{Session, Sessions, IDLE_EXPIRY};
use crate::settings::{self, IntoCopy, SettingsScope};
use crate::targets::{ManagedTarget, TargetKey};
use crate::topology::ManagedState;
use crate::traffic::{self, TrafficReply, TrafficRequest};
use crate::undo::UndoStep;
use crate::view;
use crate::view::types::{ActReply, Action, BrowseView, DevicesView, OperationDone, Refresh};

pub use search::{SearchCall, SearchChange, SearchOrigin, SearchReply, SearchVerb, TypedTargets};

/// The version of a devices command's reply.
pub const SCHEMA_VERSION: u32 = 1;
/// The soonest the panel asks again after an I/O change of the simulator.
pub const MIN_REFRESH_MS: u64 = 250;
/// How soon the panel asks again while it waits for its first gather or for the gather it has out.
pub const WAITING_REFRESH_MS: u64 = 200;
/// How soon the panel asks again while an action is pending.
pub const PENDING_REFRESH_MS: u64 = 500;
/// How soon the panel asks again while its search runs, so that finds appear as they are made.
pub const SEARCHING_REFRESH_MS: u64 = 400;
/// How long a devices request waits for its own background answer before it answers `pending`.
const ANSWER_WAIT: Duration = Duration::from_millis(25);
/// How long an action waits whose caller shows no view (`ActRequest::wait`).
const NO_VIEW_WAIT: Duration = Duration::from_secs(30);

/// The panel engine: the open panels, each behind its own lock, and the one search of this process.
#[derive(Debug, Default)]
pub struct DevicesEngine {
    /// The open panels by session, with when each was last used.
    panels: Mutex<HashMap<String, Handle>>,
    /// The searches that users start, as `trust-runtime discover` runs them.
    searches: SearchRegistry,
    /// What this computer sees by itself while a panel is open.
    looks: looks::Looks,
    /// The managed runtimes whose last start failed, which every panel of their project shows.
    failed_starts: Mutex<Vec<FailedStart>>,
    /// How long a gather waits, and how old an answer may be before a target is asked again.
    budget: Budget,
}

/// One open panel and when it was last used.
#[derive(Debug)]
struct Handle {
    /// The panel, behind its own lock: a view of one panel never waits for a slow action of another.
    panel: Arc<Mutex<Panel>>,
    /// When the panel was last used; one idle for longer than [`IDLE_EXPIRY`] is closed.
    last_used: Instant,
}

/// The state of one panel: its session and what it gathered.
#[derive(Debug)]
struct Panel {
    /// The panel's identity.
    id: String,
    /// The panel's session: its newest `seq`, its operation results and the runtime facts its
    /// actions resolve from.
    sessions: Sessions,
    /// The gather a background thread has finished, with the cache that gathered it, until a view
    /// takes both. A gather holds that cache for its whole run and never this panel, so every
    /// request still answers while it runs.
    incoming: Arc<Mutex<Option<Finished>>>,
    /// Whether a gather is out.
    gathering: bool,
    /// The gather the last view was projected from, until a finished one replaces it.
    gathered: Option<Gathered>,
    /// When `gathered` ended; an `auto` gather asks the targets again only after its period.
    gathered_at: Option<Instant>,
    /// The item the last view showed as selected, whose runtime's recent events a gather reads.
    selected: Option<String>,
    /// How many results of slow actions no view has delivered yet.
    pending: usize,
    /// The number of the newest state that was asked for: by the page, by a delivered result, or by a
    /// start or a stop that has ended.
    wanted: u64,
    /// The number of the state that the last gather for one reads. One that was out already when a
    /// state was asked for may have read the state before.
    read: u64,
    /// The number of the state that `gathered` shows.
    shown: u64,
    /// The starts, stops and restarts whose result no gather has read yet.
    moves: moves::Moves,
    /// The search that the user started, until the shelf is closed (specification 25 §2).
    asked: Option<search::AskedSearch>,
    /// What the user chose about searching.
    choices: Choices,
    /// The cards of the shelf in the order in which they were first shown.
    order: Vec<String>,
}

/// A finished gather, the cache that gathered it, and when it ended.
#[derive(Debug)]
struct Finished {
    gathered: Gathered,
    cache: Cache,
    at: Instant,
}

impl DevicesEngine {
    /// The engine without an open panel.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// One view: the whole panel from what the panel holds, the results of the slow
    /// actions since the last view, and when to ask again. A gather that is missing or older than
    /// its period is started in the background; the first view of a panel is the loading shell.
    #[must_use]
    pub fn view(&self, mut request: ViewRequest) -> ViewReply {
        if request.session.trim().is_empty() {
            return ViewReply::refused(ReplyError::new(
                "invalid_session",
                "The request named no session.",
            ));
        }
        let now = Instant::now();
        request
            .host
            .failed_starts
            .clone_from(&lock(&self.failed_starts));
        let simulator = request.host.simulator.clone();
        let seen = if request.view.look_around {
            self.looks.seen(now)
        } else {
            looks::Seen::default()
        };
        let panel = self.panel(&request.session, now);
        let mut panel = lock(&panel);
        let around = panel.around(seen, &self.searches);
        let reply = panel.view(request, &around, &self.budget, now, now_millis());
        // One that runs has started since, whoever started it.
        lock(&self.failed_starts).retain(|start| !match &start.managed {
            Some(name) => panel
                .running()
                .any(|run| run.fleet_root == start.project && run.runtime.name == *name),
            None => simulator
                .as_ref()
                .is_some_and(|simulator| simulator.runs(&start.project)),
        });
        reply
    }

    /// Keeps how the start of a runtime of `project` ended, of the managed runtime `managed` or, when
    /// that is none, of the simulator: why it failed, so that its card and its panel say it until
    /// the next start, or nothing once it runs.
    pub fn start_ended(
        &self,
        project: &Path,
        managed: Option<&str>,
        failure: Option<FleetStartFailure>,
    ) {
        let mut failed = lock(&self.failed_starts);
        failed.retain(|start| start.project != project || start.managed.as_deref() != managed);
        failed.extend(failure.map(|failure| FailedStart {
            project: project.to_owned(),
            managed: managed.map(str::to_owned),
            failure,
        }));
    }

    /// Performs one action that a view offered, through the production
    /// [`SystemFleet`].
    #[must_use]
    pub fn act(&self, request: &ActRequest) -> ActReply {
        self.act_with(request, Arc::new(SystemFleet))
    }

    /// [`Self::act`] with the managed-runtime seam `fleet`: a test passes a fake, so no process is
    /// started. The action runs on a thread of its own, on a copy of its panel's session, so the
    /// panel is not locked while the action works. An action that is not done within
    /// `ANSWER_WAIT` answers `pending`; its result arrives in a later view.
    #[must_use]
    pub fn act_with(&self, request: &ActRequest, fleet: Arc<dyn Fleet + Send + Sync>) -> ActReply {
        let now = Instant::now();
        let panel = self.panel(&request.session, now);
        let (operation, copy, host) = {
            let mut shared = lock(&panel);
            let session = shared.session(now);
            let operation = session.begin_operation();
            let copy = session.action_copy(operation.clone());
            (operation, copy, session.facts(&request.host))
        };
        // The result stays outstanding until a view delivers it, or until this request answers it
        // directly.
        lock(&panel).pending += 1;
        let handoff: Arc<Handoff<ActReply>> = Handoff::open();
        let job = Box::new(ActionJob {
            panel: Arc::clone(&panel),
            handoff: Arc::clone(&handoff),
            request: ActRequest {
                host,
                ..request.clone()
            },
            fleet,
            copy,
            operation: operation.clone(),
        });
        let spawned = thread::Builder::new()
            .name("devices-act".to_owned())
            .spawn(move || ActionJob::run(job));
        if spawned.is_err() {
            let mut shared = lock(&panel);
            shared.pending = shared.pending.saturating_sub(1);
            return actions::error(
                &actions::pane(request),
                "The panel could not start the action.",
            );
        }
        let patience = if request.wait {
            NO_VIEW_WAIT
        } else {
            ANSWER_WAIT
        };
        let reply = handoff.wait(patience).unwrap_or_else(|| {
            actions::pending(
                operation,
                actions::pane(request),
                running_text(&request.op.action).to_owned(),
            )
        });
        if reply.pending.is_none() {
            // A direct answer is the whole result, and no view delivers it.
            let mut shared = lock(&panel);
            shared.pending = shared.pending.saturating_sub(1);
        }
        reply
    }

    /// Opens or refreshes the browse pane a request names: the loading browse view
    /// first, its tree in a later poll.
    #[must_use]
    pub fn browse(&self, request: &BrowseRequest) -> BrowseView {
        let now = Instant::now();
        let panel = self.panel(&request.session, now);
        let mut shared = lock(&panel);
        let session = shared.session(now);
        let request = BrowseRequest {
            host: session.facts(&request.host),
            ..request.clone()
        };
        browse::open(session, &request)
    }

    /// Whose settings `item` shows, resolved from what the panel of `session` last showed; without an
    /// item, the open project's own (specification 25 §5.9).
    ///
    /// # Errors
    ///
    /// The panel shows no such item any more, or its project is not on this computer.
    pub fn settings_scope(
        &self,
        session: &str,
        item: Option<&str>,
    ) -> Result<SettingsScope, String> {
        let now = Instant::now();
        let panel = self.panel(session, now);
        let mut shared = lock(&panel);
        settings::scope(shared.session(now), item)
    }

    /// What the connection that `request` names carries, or a capture of it in the file that the user
    /// chose (specification 25 §5.13). The panel is not locked while the runtime is asked.
    ///
    /// # Errors
    ///
    /// The panel shows no such connection any more, its runtime cannot be reached or refuses the
    /// request, or the capture cannot be written.
    pub fn traffic(&self, request: &TrafficRequest) -> Result<TrafficReply, ReplyError> {
        let now = Instant::now();
        let panel = self.panel(&request.session, now);
        let (place, host) = {
            let mut shared = lock(&panel);
            let session = shared.session(now);
            let place = traffic::place(session, &request.item)
                .map_err(|text| ReplyError::new("not_shown", text))?;
            (place, session.facts(&request.host))
        };
        traffic::answer(&place, request, &host)
    }

    /// The folder of the project that `request` is about, whose program the caller compiles for its
    /// signals; `None` when the panel shows no such runtime or its project is elsewhere.
    #[must_use]
    pub fn plant_folder(&self, request: &PlantRequest) -> Option<PathBuf> {
        let now = Instant::now();
        let panel = self.panel(&request.session, now);
        plants::folder(lock(&panel).session(now), &request.runtime).ok()
    }

    /// What the setup window of a simulated plant asks (specification 47 §6): its draft, a check of
    /// it, or the signals of the program, whose variables `compiled` holds. Nothing is written.
    ///
    /// # Errors
    ///
    /// The panel shows no such runtime or plant any more, or the project cannot be read.
    pub fn plant(
        &self,
        request: &PlantRequest,
        compiled: Option<&Value>,
    ) -> Result<Value, ReplyError> {
        let now = Instant::now();
        let panel = self.panel(&request.session, now);
        let site = plants::site(lock(&panel).session(now), request)
            .map_err(|text| ReplyError::new("not_shown", text))?;
        plants::answer(&site, request, compiled)
    }

    /// Brings the connection `item`, whose settings were just saved in the project's files, into the run
    /// target that has a copy of the project too, so that a restart is enough to use them. It is `saved_as`
    /// from now on. Whether the run target took them (specification 25 §5.9). The panel is not locked while
    /// the run target is asked.
    #[must_use]
    pub fn store_in_copy(
        &self,
        session: &str,
        item: &str,
        saved_as: &str,
        host: &HostFacts,
    ) -> bool {
        let now = Instant::now();
        let panel = self.panel(session, now);
        let (change, facts) = {
            let mut shared = lock(&panel);
            let session = shared.session(now);
            (IntoCopy::of(session, item), session.facts(host))
        };
        change.is_some_and(|change| change.store(saved_as, &facts))
    }

    /// Keeps what a saved change of the settings replaced, and gives the button that puts it back
    /// (specification 25 §5.9).
    #[must_use]
    pub fn keep_undo(&self, session: &str, step: UndoStep) -> Action {
        let button = step.button();
        let now = Instant::now();
        let panel = self.panel(session, now);
        let mut shared = lock(&panel);
        shared.session(now).keep_undo(step);
        button
    }

    /// The runtimes that the open panels show, each once by its control endpoint, with the name it has
    /// there before the place that tells two of one name apart: the controller bar names a runtime as
    /// Devices & Connections does (specification 25 §5.1). Empty while no panel is open.
    #[must_use]
    pub fn runtime_names(&self) -> Vec<(String, String)> {
        let panels: Vec<Arc<Mutex<Panel>>> = lock(&self.panels)
            .values()
            .map(|handle| Arc::clone(&handle.panel))
            .collect();
        let mut names: Vec<(String, String)> = Vec::new();
        for panel in panels {
            let panel = lock(&panel);
            for runtime in panel.sessions.runtimes() {
                let Some(endpoint) = runtime
                    .control_endpoint
                    .as_deref()
                    .map(str::trim)
                    .filter(|endpoint| !endpoint.is_empty())
                else {
                    continue;
                };
                if !names.iter().any(|(known, _)| known == endpoint) {
                    names.push((endpoint.to_owned(), runtime.base_name.clone()));
                }
            }
        }
        names
    }

    /// Ends a session and the search it started.
    #[must_use]
    pub fn close(&self, session: &str) -> CloseReply {
        let handle = lock(&self.panels).remove(session);
        let closed = handle.is_some();
        if let Some(handle) = handle {
            lock(&handle.panel).end_search(&self.searches);
        }
        CloseReply {
            session: session.to_owned(),
            closed,
        }
    }

    /// The panel of `session`, opened when it is new. Every panel that stayed idle for longer than
    /// [`IDLE_EXPIRY`] is closed first, with its search.
    fn panel(&self, session: &str, now: Instant) -> Arc<Mutex<Panel>> {
        let mut panels = lock(&self.panels);
        let expired: Vec<String> = panels
            .iter()
            .filter(|(id, handle)| {
                *id != session && now.saturating_duration_since(handle.last_used) > IDLE_EXPIRY
            })
            .map(|(id, _)| id.clone())
            .collect();
        for handle in expired.iter().filter_map(|id| panels.remove(id)) {
            lock(&handle.panel).end_search(&self.searches);
        }
        let handle = panels
            .entry(session.to_owned())
            .or_insert_with(|| new_handle(session, now));
        handle.last_used = now;
        Arc::clone(&handle.panel)
    }
}

/// One action on its own thread: it works on a copy of its panel's session and hands
/// its answer to the request that started it.
struct ActionJob {
    /// The panel that started the action, locked only briefly to keep what the action queued.
    panel: Arc<Mutex<Panel>>,
    /// The hand-over to the request that waits for the answer.
    handoff: Arc<Handoff<ActReply>>,
    /// The action, as the view offered it.
    request: ActRequest,
    /// The managed-runtime seam of the action.
    fleet: Arc<dyn Fleet + Send + Sync>,
    /// The session copy that the action works on.
    copy: Session,
    /// The action's operation identity, as its pending reply names it.
    operation: String,
}

impl ActionJob {
    /// Performs the action and hands its answer on. An answer that comes after its request has left
    /// is delivered in a later view, exactly once, unless the action queued its own result, as a
    /// managed Start or Stop does.
    fn run(job: Box<Self>) {
        let Self {
            panel,
            handoff,
            request,
            fleet,
            mut copy,
            operation,
        } = *job;
        let reply = actions::act_with(&mut copy, &request, fleet.as_ref());
        lock(&panel).absorb(&mut copy);
        let Err(late) = handoff.finish(reply) else {
            return;
        };
        // An action that answers `pending` has queued its own result already.
        if late.pending.is_none() {
            lock(&panel).deliver(OperationDone {
                operation,
                notice: late.notice,
                effects: late.effects,
                close_pane: late.close_pane,
                refresh: late.refresh,
                form: late.form,
                open: late.open,
            });
        }
    }
}

impl Panel {
    /// The managed runtimes that the last gather found running.
    fn running(&self) -> impl Iterator<Item = &ManagedTarget> {
        self.gathered
            .iter()
            .flat_map(|gathered| &gathered.targets)
            .filter(|report| report.managed_state() == Some(ManagedState::Running))
            .filter_map(|report| report.target.managed.as_ref())
    }

    /// A panel that has not gathered yet.
    fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            sessions: Sessions::default(),
            incoming: Arc::new(Mutex::new(None)),
            gathering: false,
            gathered: None,
            gathered_at: None,
            selected: None,
            pending: 0,
            wanted: 0,
            read: 0,
            shown: 0,
            moves: moves::Moves::default(),
            asked: None,
            choices: Choices::default(),
            order: Vec::new(),
        }
    }

    /// The panel's session, opened when it is new and marked as used at `now`.
    fn session(&mut self, now: Instant) -> &mut Session {
        self.sessions.session(&self.id, now)
    }

    /// Keeps what an action queued on its copy of the session.
    fn absorb(&mut self, copy: &mut Session) {
        self.session(Instant::now()).absorb_action(copy);
    }

    /// Queues the result of an action whose request has left.
    fn deliver(&mut self, done: OperationDone) {
        self.session(Instant::now()).complete_operation(done);
    }

    /// What was found around this computer, with how the panel's search stands.
    fn around(&mut self, seen: looks::Seen, registry: &SearchRegistry) -> Around {
        Around {
            here: seen.devices,
            own: seen.own,
            this_computer: ThisComputer::read(),
            asked: self.asked.as_mut().map(|asked| asked.stands(registry)),
            choices: self.search_choices(),
            order: self.order.clone(),
        }
    }

    /// One view of this panel: the gather it already has, the results of the slow
    /// actions, and the gather it starts for the next poll.
    fn view(
        &mut self,
        mut request: ViewRequest,
        around: &Around,
        budget: &Budget,
        now: Instant,
        now_ms: u64,
    ) -> ViewReply {
        self.install(now);
        let ended = self.moves.follow(&mut request.host.transitions);
        let (newest, done, projected) = {
            let gathered = self.gathered.as_ref();
            let session = self.sessions.session(&self.id, now);
            let newest = session.accept(request.seq);
            let done = session.take_operations_done();
            let projected = gathered.map(|gathered| {
                let mut projected = view::project_around(gathered, &request, None, now_ms, around);
                session.remember(gathered, &projected);
                settings::offer(session, &mut projected);
                projected
            });
            (newest, done, projected)
        };
        self.pending = self.pending.saturating_sub(done.len());
        // A delivered result that asks for a refresh makes the next poll come at
        // once, and a gather of the new state starts as soon as none is out.
        let asked = done
            .iter()
            .filter_map(|item| refresh_delay_ms(item.refresh))
            .min();
        if ended
            || newest && request.gather == GatherMode::Now
            || done.iter().any(|item| item.refresh == Refresh::Now)
        {
            self.wanted += 1;
        }
        self.selected.clone_from(&request.view.selected);
        // `none` asks nothing: the answer comes from what the session holds.
        let old = request.gather == GatherMode::Auto
            && self
                .gathered_at
                .is_none_or(|at| now.saturating_duration_since(at) >= budget.period);
        if self.read < self.wanted && !self.gathering {
            self.read = self.wanted;
            let refresh = ViewRequest {
                gather: GatherMode::Now,
                ..request.clone()
            };
            self.start_gather(&refresh, budget, now);
        } else if newest && old && !self.gathering {
            self.start_gather(&request, budget, now);
        }
        let searching = around
            .asked
            .as_ref()
            .is_some_and(|asked| asked.error.is_none() && asked.status.running());
        let normal = if self.gathered.is_none() || self.gathering {
            WAITING_REFRESH_MS
        } else if searching {
            SEARCHING_REFRESH_MS
        } else if self.pending > 0 {
            PENDING_REFRESH_MS
        } else {
            millis(budget.period)
        };
        let next_refresh_ms = asked.map_or(normal, |delay| delay.min(normal));
        let view =
            projected.unwrap_or_else(|| view::project(&nothing_gathered(), &request, None, now_ms));
        self.order
            .extend(found::newly_shown(&view.shelf, &self.order));
        ViewReply {
            schema_version: SCHEMA_VERSION,
            session: request.session,
            seq: request.seq,
            next_refresh_ms,
            min_refresh_ms: MIN_REFRESH_MS,
            wanted: self.wanted,
            shown: self.shown,
            operations_done: done,
            view: Some(view),
            error: None,
        }
    }

    /// Installs the gather a background thread finished, with the cache that gathered it (design
    /// §1.5).
    fn install(&mut self, now: Instant) {
        let Some(finished) = lock(&self.incoming).take() else {
            return;
        };
        let Finished {
            gathered,
            cache,
            at,
        } = finished;
        *self.sessions.session(&self.id, now).cache_mut() = cache;
        self.gathered = Some(gathered);
        self.gathered_at = Some(at);
        self.gathering = false;
        self.shown = self.read;
        self.moves.gather_finished();
    }

    /// Asks every target again on a thread of its own. The thread holds the gather's
    /// cache and never this panel, so every request still answers while it runs.
    fn start_gather(&mut self, request: &ViewRequest, budget: &Budget, now: Instant) {
        let events_for = self.events_target();
        let incoming = Arc::clone(&self.incoming);
        let request = request.clone();
        let budget = *budget;
        let cache = std::mem::take(self.sessions.session(&self.id, now).cache_mut());
        self.gathering = true;
        self.moves.gather_started();
        let spawned = thread::Builder::new()
            .name("devices-gather".to_owned())
            .spawn(move || {
                let mut cache = cache;
                let gathered = gather(&request, events_for.as_ref(), &mut cache, &budget);
                *lock(&incoming) = Some(Finished {
                    gathered,
                    cache,
                    at: Instant::now(),
                });
            });
        if spawned.is_err() {
            // Nothing was gathered, and the cache went with the thread that could not start: the
            // next view asks again and reads the project's files again.
            self.gathering = false;
        }
    }

    /// The target whose recent events a gather reads: the selected runtime's, by the control
    /// endpoint the last view showed for it.
    fn events_target(&mut self) -> Option<TargetKey> {
        let selected = self.selected.as_deref()?;
        let gathered = self.gathered.as_ref()?;
        let endpoint = self
            .sessions
            .session(&self.id, Instant::now())
            .runtime(selected)?
            .control_endpoint
            .clone()?;
        gathered
            .targets
            .iter()
            .find(|report| report.target.endpoint == endpoint)
            .map(|report| report.target.key())
    }
}

/// A panel that has not been used yet.
fn new_handle(session: &str, now: Instant) -> Handle {
    Handle {
        panel: Arc::new(Mutex::new(Panel::new(session))),
        last_used: now,
    }
}

/// How soon the panel asks again after a delivered result that asks for a refresh:
/// at once for `now`, within the pending cadence for `soon`, and not because of it for `none`.
fn refresh_delay_ms(refresh: Refresh) -> Option<u64> {
    match refresh {
        Refresh::Now => Some(0),
        Refresh::Soon => Some(PENDING_REFRESH_MS),
        Refresh::None => None,
    }
}

/// What an action shows while it runs, when its request has left without the answer (design
/// §1.4.1).
fn running_text(action: &str) -> &'static str {
    match action {
        "runtime.program_start" => "Starting…",
        "runtime.program_resume" => "Resuming…",
        "runtime.program_stop" => "Stopping…",
        "runtime.program_restart" => "Restarting…",
        "runtime.add" => "Adding…",
        "runtime.use_free_ports" => "Looking for a free port…",
        "connection.test" | "connection.diagnose" => "Testing…",
        "connection.save" | "browse.save" | "runtime.allow" => "Saving…",
        "browse.server" => "Asking the server…",
        "ads.route_add" => "Creating the route…",
        _ => "Working…",
    }
}

/// The answer of `trust-lsp.devicesView`: the panel, the results of the slow
/// actions since the last view, and when the extension asks again.
#[derive(Debug, Clone, Serialize)]
pub struct ViewReply {
    /// [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// The panel's session.
    pub session: String,
    /// The request's number.
    pub seq: u64,
    /// When the extension asks again.
    pub next_refresh_ms: u64,
    /// The soonest the extension asks again, such as after an I/O change.
    pub min_refresh_ms: u64,
    /// The number of the newest state that was asked for, with this request's `gather: now` and the
    /// results in it. What came of an action is said with the first view that shows the state that was
    /// the newest one then, or a later one (specification 25 §5.11).
    pub wanted: u64,
    /// The number of the state that the view shows.
    pub shown: u64,
    /// The results of the slow actions, each delivered once (specification 25 §5.13).
    pub operations_done: Vec<OperationDone>,
    /// The whole panel; absent only when the request could not be answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<DevicesView>,
    /// Why the panel could not be shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ReplyError>,
}

impl ViewReply {
    /// A reply that names no panel: the request itself was refused. The next-refresh values are
    /// the shortest of a live panel's, so a refused reply never makes the extension poll at once.
    #[must_use]
    fn refused(error: ReplyError) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            session: String::new(),
            seq: 0,
            next_refresh_ms: WAITING_REFRESH_MS,
            min_refresh_ms: MIN_REFRESH_MS,
            wanted: 0,
            shown: 0,
            operations_done: Vec::new(),
            view: None,
            error: Some(error),
        }
    }
}

/// The answer of `trust-lsp.devicesClose`.
#[derive(Debug, Clone, Serialize)]
pub struct CloseReply {
    /// The panel's session.
    pub session: String,
    /// Whether that session was open.
    pub closed: bool,
}

/// Why a devices command could not answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplyError {
    /// The stable code.
    pub code: String,
    /// The text for the user.
    pub message: String,
}

impl ReplyError {
    /// An error with the stable code `code`.
    #[must_use]
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }
}

/// A gather of nothing: no project and no target has answered, so the first view of a session
/// draws the panel's own frame while the background gather runs. Its catalog is the
/// one the tool knows before a runtime has served one: no protocol at all.
fn nothing_gathered() -> Gathered {
    Gathered {
        project: ProjectInputs {
            projects: Vec::new(),
            chosen: None,
            topology: None,
            managed: Ok(Vec::new()),
            managed_topologies: std::collections::BTreeMap::new(),
            managed_sources: std::collections::BTreeMap::new(),
            runtimes: Vec::new(),
            computers: Ok(Vec::new()),
            catalog: Ok(json!({ "protocols": [] })),
        },
        targets: Vec::new(),
        plants: Plants::default(),
    }
}

/// The time of a view, in milliseconds since the Unix epoch.
fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, millis)
}

/// `duration` in whole milliseconds, saturating.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// Locks `mutex`, recovering a poisoned lock: the threads this module starts write plain values,
/// and a panic of one leaves the others' state whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
impl DevicesEngine {
    /// Whether the gather of `session` is still out, so a test waits for the next poll.
    pub(crate) fn gathering(&self, session: &str) -> bool {
        let panels = lock(&self.panels);
        panels
            .get(session)
            .is_some_and(|handle| lock(&handle.panel).gathering)
    }
}
