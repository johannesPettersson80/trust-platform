//! The search that the user starts (specification 25 §2; specification 11, "One search"): on this computer,
//! through the search registry of this process, or inside a runtime of the canvas (`follow`). The engine
//! keeps it for its panel, and every view says how it stands, so the webview asks for nothing but its view.

mod follow;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use trust_runtime::search::project_choices::{self, Memory};
use trust_runtime::search::{
    SearchHost, SearchRegistry, SearchRequest, SearchState, SearchTargets, SourceId,
};

use self::follow::{Follower, Reach, Wish};
use super::{lock, DevicesEngine, Panel, ReplyError};
use crate::found::{self, Asked, Choices, Origin, Status};
use crate::request::HostFacts;
use crate::texts::search as texts;

/// One `trust-lsp.devicesSearch` request.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchCall {
    /// The panel's session.
    pub session: String,
    /// What to do.
    pub verb: SearchVerb,
    /// Where a `start` searches.
    #[serde(default)]
    pub origin: SearchOrigin,
    /// The addresses that a `start` looks at besides.
    #[serde(default)]
    pub targets: TypedTargets,
    /// Whether the user confirmed that the search reads a fieldbus.
    #[serde(default)]
    pub confirm_fieldbus_scan: bool,
    /// What a `choose` changes.
    #[serde(default)]
    pub change: Option<SearchChange>,
    /// The facts that only VS Code knows: the tokens, and the ports of the `TwinCAT` setting.
    #[serde(default)]
    pub host: HostFacts,
}

/// What a search request does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchVerb {
    /// Starts a search, in place of the one before it.
    #[default]
    Start,
    /// Repeats the last search.
    Again,
    /// Ends the search and keeps what it found.
    Cancel,
    /// Keeps a choice about searching.
    Choose,
    /// Ends the search and forgets it.
    Close,
}

/// Where a search runs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchOrigin {
    /// On this computer.
    #[default]
    ThisHost,
    /// Inside the runtime that the canvas shows under this item.
    Runtime(String),
}

impl From<SearchOrigin> for Origin {
    fn from(origin: SearchOrigin) -> Self {
        match origin {
            SearchOrigin::ThisHost => Self::Here,
            SearchOrigin::Runtime(item) => Self::Runtime(item),
        }
    }
}

/// The addresses to look at, as the user typed them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypedTargets {
    /// One or more names or IP addresses with an optional port, with a comma or a blank between them.
    pub hosts: String,
    /// One IPv4 network of at most 256 addresses.
    pub cidr: String,
}

impl TypedTargets {
    /// The targets of a search, or why it cannot look there.
    fn read(&self) -> Result<SearchTargets, ReplyError> {
        let hosts: Vec<String> = self
            .hosts
            .split(|part: char| part.is_whitespace() || matches!(part, ',' | ';'))
            .filter(|host| !host.is_empty())
            .map(str::to_owned)
            .collect();
        let cidr = Some(self.cidr.trim().to_owned()).filter(|cidr| !cidr.is_empty());
        let targets = SearchTargets { hosts, cidr };
        if targets.check_hosts().is_err() {
            return Err(ReplyError::new(
                "invalid_address",
                texts::not_an_address(self.hosts.trim()),
            ));
        }
        if targets.check_subnet().is_err() {
            return Err(ReplyError::new(
                "invalid_network",
                texts::not_a_network(self.cidr.trim()),
            ));
        }
        Ok(targets)
    }
}

/// One choice about searching. The project remembers the kinds and what it ignores; the others last as long
/// as the panel.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchChange {
    /// Whether searches look for a kind of thing.
    Select {
        /// The kind.
        source: String,
        /// Whether it is ticked.
        checked: bool,
    },
    /// Whether the project ignores a found device.
    Ignore {
        /// The device's identity in the search.
        device: String,
        /// Whether it is ignored.
        ignored: bool,
    },
    /// Whether the ignored devices are shown nevertheless.
    ShowIgnored {
        /// Whether they are shown.
        shown: bool,
    },
    /// Whether the last search is compared with the project.
    Compare {
        /// Whether it is.
        shown: bool,
    },
    /// Where the next search of the options runs.
    Origin {
        /// The place.
        origin: SearchOrigin,
    },
}

/// The answer of `trust-lsp.devicesSearch`: nothing but why the request was refused. What the search finds
/// comes with the panel's views.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SearchReply {
    /// Why the request was refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ReplyError>,
}

/// The search that the user started, with what repeats it.
#[derive(Debug)]
pub(super) struct AskedSearch {
    request: Search,
    run: Run,
}

/// What a search looks for, and where.
#[derive(Debug, Clone, Default)]
struct Search {
    origin: Origin,
    kinds: Vec<SourceId>,
    targets: SearchTargets,
    /// Whether it reads a fieldbus, which the user confirmed.
    fieldbus: bool,
}

/// Who runs it.
#[derive(Debug)]
enum Run {
    /// This process, which keeps a search for a while after its end; the panel keeps how it ended.
    Here { id: String, last: Status },
    /// A runtime.
    There(Arc<Follower>),
    /// Nobody, for this reason.
    Nobody(String),
}

impl AskedSearch {
    /// How it stands.
    pub(super) fn stands(&mut self, registry: &SearchRegistry) -> Asked {
        let (status, error) = match &mut self.run {
            Run::Here { id, last } => {
                if last.running() {
                    match registry.status(id, None) {
                        Ok(status) => *last = Status::of(status),
                        Err(_) => last.state = SearchState::Cancelled,
                    }
                }
                (last.clone(), None)
            }
            Run::There(follower) => follower.stands(),
            Run::Nobody(reason) => (Status::default(), Some(reason.clone())),
        };
        Asked {
            origin: self.request.origin.clone(),
            fieldbus: self.request.fieldbus,
            status,
            error,
        }
    }

    /// Ends it. `forget` says that nobody looks at it any more.
    pub(super) fn end(&self, registry: &SearchRegistry, forget: bool) {
        match &self.run {
            Run::Here { id, .. } => {
                // One that the registry does not keep any more has ended.
                let _ = registry.cancel(id);
            }
            Run::There(follower) => follower.wish(if forget { Wish::Forget } else { Wish::Cancel }),
            Run::Nobody(_) => {}
        }
    }
}

impl DevicesEngine {
    /// Starts, repeats, ends or closes the search of a panel, or keeps a choice about searching. The next
    /// view of the panel shows the outcome.
    #[must_use]
    pub fn search(&self, call: &SearchCall) -> SearchReply {
        let now = Instant::now();
        let panel = self.panel(&call.session, now);
        let mut panel = lock(&panel);
        let done = match call.verb {
            SearchVerb::Start => call.targets.read().map(|targets| {
                let origin = Origin::from(call.origin.clone());
                let search = Search {
                    kinds: panel.kinds(&origin, call.confirm_fieldbus_scan),
                    origin,
                    targets,
                    fieldbus: call.confirm_fieldbus_scan,
                };
                panel.start_search(search, &call.host, &self.searches, now);
            }),
            SearchVerb::Again => {
                let search = match &panel.asked {
                    // A bus is read again only when the user confirms it again.
                    Some(asked) if asked.request.fieldbus && !call.confirm_fieldbus_scan => {
                        let mut search = asked.request.clone();
                        search.fieldbus = false;
                        search.kinds.retain(|kind| *kind != SourceId::Ethercat);
                        search
                    }
                    Some(asked) => asked.request.clone(),
                    None => Search {
                        kinds: panel.kinds(&Origin::Here, false),
                        ..Search::default()
                    },
                };
                panel.start_search(search, &call.host, &self.searches, now);
                Ok(())
            }
            SearchVerb::Cancel => {
                if let Some(asked) = &panel.asked {
                    asked.end(&self.searches, false);
                }
                Ok(())
            }
            SearchVerb::Choose => panel.choose(call.change.as_ref()),
            SearchVerb::Close => {
                panel.end_search(&self.searches);
                Ok(())
            }
        };
        SearchReply { error: done.err() }
    }
}

impl Panel {
    /// Ends the panel's search and forgets it.
    pub(super) fn end_search(&mut self, registry: &SearchRegistry) {
        if let Some(asked) = self.asked.take() {
            asked.end(registry, true);
        }
    }

    /// What the user chose about searching: the panel's own choices with what the project remembers. The
    /// project's file is read each time, so an `Ignore` counts at once, whoever writes it.
    pub(super) fn search_choices(&self) -> Choices {
        let mut choices = self.choices.clone();
        if let Some(folder) = self.project_folder() {
            match project_choices::load(folder) {
                Ok(memory) => {
                    choices.kinds = memory.protocols;
                    choices.ignored = memory.ignored;
                }
                Err(reason) => choices.error = Some(texts::choices_unreadable(&reason)),
            }
        }
        choices
    }

    /// The folder of the open project.
    fn project_folder(&self) -> Option<&Path> {
        self.gathered.as_ref()?.project.chosen.as_deref()
    }

    /// The kinds that a search from `origin` looks for: the ticked ones that can be found from there, or
    /// all of them when none is. A fieldbus is read only when the user confirmed it.
    fn kinds(&self, origin: &Origin, fieldbus: bool) -> Vec<SourceId> {
        let chosen = self.search_choices().kinds;
        let reached: Vec<SourceId> = SourceId::ALL
            .into_iter()
            .filter(|kind| found::reaches(origin, *kind))
            .filter(|kind| *kind != SourceId::Ethercat || fieldbus)
            .collect();
        let ticked: Vec<SourceId> = reached
            .iter()
            .copied()
            .filter(|kind| {
                chosen.as_ref().map_or_else(
                    || found::by_default(*kind),
                    |names| names.iter().any(|name| name == kind.as_str()),
                )
            })
            .collect();
        if ticked.is_empty() {
            reached
        } else {
            ticked
        }
    }

    /// Runs `search` in place of the one before it.
    fn start_search(
        &mut self,
        search: Search,
        host: &HostFacts,
        registry: &SearchRegistry,
        now: Instant,
    ) {
        self.end_search(registry);
        // The comparison belongs to the search that it was asked for.
        self.choices.compare = false;
        self.choices.origin = search.origin.clone();
        let ports = &host.settings.ads_discovery_ports;
        let ads_ports = (!ports.is_empty()).then(|| json!(ports));
        let run = match &search.origin {
            Origin::Here => {
                let request = SearchRequest {
                    only: Some(search.kinds.clone()),
                    targets: search.targets.clone(),
                    ads_ports,
                    ..SearchRequest::default()
                };
                match registry.start(request, SearchHost::ThisHost) {
                    Ok(id) => Run::Here {
                        id,
                        last: Status::default(),
                    },
                    Err(error) => Run::Nobody(texts::cannot_start(&error.to_string())),
                }
            }
            Origin::Runtime(item) => match self.reach(item, host, now) {
                Some(runtime) => Run::There(Follower::start(
                    runtime,
                    params(&search, ads_ports.as_ref()),
                )),
                None => Run::Nobody(texts::RUNTIME_GONE.to_owned()),
            },
        };
        self.asked = Some(AskedSearch {
            request: search,
            run,
        });
    }

    /// How the runtime that the canvas shows under `item` is reached.
    fn reach(&mut self, item: &str, host: &HostFacts, now: Instant) -> Option<Reach> {
        let session = self.session(now);
        let host = session.facts(host);
        let runtime = session.runtime(item)?;
        let endpoint = runtime.control_endpoint.as_deref()?.trim();
        (!endpoint.is_empty()).then(|| Reach {
            name: runtime.name.clone(),
            endpoint: endpoint.to_owned(),
            token: host.token(endpoint).cloned(),
        })
    }

    /// Keeps one choice about searching.
    fn choose(&mut self, change: Option<&SearchChange>) -> Result<(), ReplyError> {
        match change {
            None => {}
            Some(SearchChange::ShowIgnored { shown }) => self.choices.show_ignored = *shown,
            Some(SearchChange::Compare { shown }) => self.choices.compare = *shown,
            Some(SearchChange::Origin { origin }) => self.choices.origin = origin.clone().into(),
            Some(SearchChange::Select { source, checked }) => {
                match self.project_folder().map(Path::to_owned) {
                    Some(folder) => remember(&folder, |memory| {
                        memory.protocols = Some(ticked(memory.protocols.take(), source, *checked));
                    })?,
                    None => {
                        self.choices.kinds =
                            Some(ticked(self.choices.kinds.take(), source, *checked));
                    }
                }
            }
            Some(SearchChange::Ignore { device, ignored }) => {
                let folder = self
                    .project_folder()
                    .ok_or_else(|| ReplyError::new("no_project", texts::OPEN_A_PROJECT))?;
                remember(folder, |memory| {
                    if *ignored {
                        memory.ignored.insert(device.clone());
                    } else {
                        memory.ignored.remove(device);
                    }
                })?;
            }
        }
        Ok(())
    }
}

/// The parameters of `comm.search.start` for a search inside a runtime.
fn params(search: &Search, ads_ports: Option<&Value>) -> Value {
    let mut params = json!({
        "origin": "runtime",
        "only": search.kinds,
        "targets": { "hosts": search.targets.hosts, "cidr": search.targets.cidr },
        "confirm_fieldbus_scan": search.fieldbus,
    });
    if let Some(ports) = ads_ports {
        params["ads_ports"] = ports.clone();
    }
    params
}

/// The kinds of `before` with `source` ticked or not; without an own choice every kind was ticked that a
/// search looks for by itself.
fn ticked(before: Option<Vec<String>>, source: &str, checked: bool) -> Vec<String> {
    let mut kinds = before.unwrap_or_else(|| {
        SourceId::ALL
            .into_iter()
            .filter(|kind| *kind != SourceId::Bluetooth && found::by_default(*kind))
            .map(|kind| kind.as_str().to_owned())
            .collect()
    });
    kinds.retain(|name| name != source);
    if checked {
        kinds.push(source.to_owned());
    }
    kinds
}

/// Changes what the project in `folder` remembers of its searches.
fn remember(folder: &Path, change: impl FnOnce(&mut Memory)) -> Result<(), ReplyError> {
    let mut memory = project_choices::load(folder).map_err(|reason| {
        ReplyError::new("choices_unreadable", texts::choices_unreadable(&reason))
    })?;
    change(&mut memory);
    project_choices::save(folder, &memory)
        .map_err(|reason| ReplyError::new("choices_unsaved", texts::choices_unsaved(&reason)))
}
