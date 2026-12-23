//! What the last view showed of each runtime: the panel's session keeps one
//! entry per runtime, so that an action resolves the runtime it writes to, and the connection and
//! instance ID it names, from the panel's own facts and never from a fact the extension sent
//! (specification 25 §5.14).

use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::gather::Gathered;
use crate::panes::forms::Catalog;
use crate::topology;
use crate::view::types::{Action, Computer, ItemId, Mark, Runtime, RuntimeIcon};

/// One runtime, as the last view showed it.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the flags are independent facts of the runtime"
)]
pub struct KnownRuntime {
    /// Its identity.
    pub id: ItemId,
    /// The name its card shows.
    pub name: String,
    /// Its name without the place that tells two runtimes of one name apart: the name it reports or
    /// was given (specification 25 §5.1).
    pub base_name: String,
    /// The control endpoint the panel reaches it through, which its actions write to; absent when
    /// it has none.
    pub control_endpoint: Option<String>,
    /// Whether it answered `status` this round.
    pub answers: bool,
    /// The folder of its project on this computer, whose files hold its settings; `None` for a
    /// runtime whose project is not here.
    pub folder: Option<PathBuf>,
    /// Whether it runs a copy of that project, as a run target does after a Download.
    pub runs_copy: bool,
    /// Whether it is the simulator.
    pub simulator: bool,
    /// Whether it is the truST of a chip.
    pub chip: bool,
    /// The operating system of its computer, such as `windows`; empty while nobody knows it, and for a
    /// chip.
    pub system: String,
    /// The buttons that its panel offered, which the settings name as their next step.
    pub actions: Vec<Action>,
    /// The catalog its runtime serves, else the tool's own (specification 25 §5.14); `None` when
    /// neither is available.
    pub catalog: Option<Catalog>,
    /// Its connections, in the order its card showed them.
    pub connections: Vec<KnownConnection>,
}

impl KnownRuntime {
    /// What the last view showed of `runtime`. `gathered` is the gather that the
    /// view was projected from, which tells the catalog the runtime serves.
    #[must_use]
    pub fn of(gathered: &Gathered, runtime: &Runtime) -> Self {
        Self {
            id: runtime.id.clone(),
            name: runtime.name.clone(),
            base_name: runtime.base_name.clone(),
            control_endpoint: runtime.control_endpoint.clone(),
            answers: runtime.answers,
            folder: runtime.folder.clone(),
            runs_copy: runtime.runs_copy,
            simulator: runtime.icon == RuntimeIcon::Simulator,
            chip: runtime.icon == RuntimeIcon::Chip,
            system: runtime.system.clone(),
            actions: runtime
                .inspector
                .primary
                .iter()
                .chain(&runtime.inspector.secondary)
                .cloned()
                .collect(),
            catalog: Catalog::for_runtime(gathered, runtime.control_endpoint.as_deref()),
            connections: runtime
                .connections
                .iter()
                .map(|connection| KnownConnection {
                    id: connection.id.clone(),
                    name: connection.name.clone(),
                    instance_id: topology::connection_instance_id(connection.id.as_str()),
                    protocol: connection.protocol.clone(),
                    params: connection
                        .params
                        .as_ref()
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default(),
                    params_known: connection.params.as_ref().is_some_and(Value::is_object),
                    disabled: connection.marks.contains(&Mark::Disabled),
                    still_runs: connection.still_runs,
                    link: connection.link.clone(),
                })
                .collect(),
        }
    }

    /// Whether a connection can be saved to it: into the files of its project on this computer, or
    /// over its control endpoint while it answers (specification 25 §5.14).
    #[must_use]
    pub fn accepts_connections(&self) -> bool {
        self.folder.is_some() || (self.answers && self.control_endpoint.is_some())
    }

    /// Whether it can have a simulated plant: its project is on this computer, and it runs that project
    /// and no copy of it (specification 25 §5.2).
    #[must_use]
    pub fn has_plants(&self) -> bool {
        self.folder.is_some() && !self.runs_copy
    }

    /// The action `id` of the runtime's card, when it can be chosen now.
    #[must_use]
    pub fn step(&self, id: &str) -> Option<Action> {
        self.actions
            .iter()
            .find(|action| action.id == id && action.enabled)
            .cloned()
    }

    /// The connection that the last view showed under the item ID `id`; `None` when it showed no
    /// such connection.
    #[must_use]
    pub fn connection(&self, id: &str) -> Option<&KnownConnection> {
        self.connections
            .iter()
            .find(|connection| connection.id.as_str() == id)
    }
}

/// A chip that keeps settings of its own, as the last view showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownChip {
    /// The identity of its frame.
    pub id: ItemId,
    /// What its frame is headed.
    pub title: String,
    /// What it is, such as `ESP32-C6`.
    pub model: String,
    /// The control endpoint of its runtime, which reads and stores the settings.
    pub endpoint: String,
    /// Its runtime.
    pub runtime: ItemId,
}

impl KnownChip {
    /// The chip of the frame `computer`, once its runtime answers.
    #[must_use]
    pub fn of(computer: &Computer) -> Option<Self> {
        let runtime = computer.runtimes.iter().find(|runtime| runtime.answers)?;
        Some(Self {
            id: computer.id.clone(),
            title: computer.heading.clone(),
            model: computer.chip.clone()?,
            endpoint: runtime.control_endpoint.clone()?,
            runtime: runtime.id.clone(),
        })
    }
}

/// Tells one configuration of a connection from another. A button carries that of the connection it was
/// shown for: a driver is known by its place in the file, where another one may stand by now.
#[must_use]
pub(crate) fn fingerprint(params: &Map<String, Value>) -> String {
    // FNV-1a, which is the same in every build: the views are compared with stored ones.
    let hash = serde_json::to_string(params)
        .unwrap_or_default()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// One connection of a runtime, as the last view showed it.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownConnection {
    /// Its item ID.
    pub id: ItemId,
    /// The name its card shows.
    pub name: String,
    /// The `instance_id` that a `comm.apply` addresses it with (specification 11 §6.8.1a);
    /// absent when the item ID names no connection of a runtime.
    pub instance_id: Option<String>,
    /// Its protocol.
    pub protocol: String,
    /// Its configuration without secrets.
    pub params: Map<String, Value>,
    /// Whether the view gave its configuration: a connection that the drawn simulator shows has
    /// none, and its form names none in its actions (specification 25 §5.9).
    pub params_known: bool,
    /// Whether it is disabled.
    pub disabled: bool,
    /// Whether the running program uses it although it is disabled.
    pub still_runs: bool,
    /// The link of a socket block whose runtime answers.
    pub link: Option<String>,
}
