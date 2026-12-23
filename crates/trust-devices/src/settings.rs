//! Whose settings an item shows (specification 25 §5.9): the project that holds them, the files and
//! the table of the item, the words of its form, and what puts a saved change into use.
//!
//! The item is resolved from what the session last showed. The webview names an item, never a file
//! or a position in one, so a request cannot reach a document that the panel did not offer.

use std::path::PathBuf;

use serde_json::{json, Value};
use trust_runtime::io::link_protocol;

use crate::actions::write;
use crate::in_use::{Change, InUse};
use crate::panes::forms::Catalog;
use crate::request::HostFacts;
use crate::session::{KnownChip, KnownConnection, KnownRuntime, Session};
use crate::texts::chips as chip_texts;
use crate::texts::forms::CANCEL;
use crate::texts::settings as texts;
use crate::topology;
use crate::view::types::{Action, Confirm, DevicesView, Emphasis, Inspector, ItemId, Op, UiOp};

/// The settings of one item.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsScope {
    /// What the settings belong to.
    pub owner: SettingsOwner,
    /// Its name, as the panel shows it.
    pub title: String,
    /// The project folder that holds the files; empty for a chip's own settings.
    pub folder: PathBuf,
    /// The words of the forms, so that a setting has one name wherever it is edited.
    pub catalog: Option<Catalog>,
    /// Whether the simulator uses them.
    pub simulator: bool,
    /// Who puts a saved change to use, and how.
    pub in_use: InUse,
}

impl SettingsScope {
    /// What a change of these settings is while the user has not made one yet.
    #[must_use]
    pub fn a_change(&self) -> Change {
        match &self.owner {
            SettingsOwner::Connection { protocol, .. } => Change::of(protocol),
            _ => Change::of_a_device(),
        }
    }

    /// Whether a runtime that has a copy of the project takes `change` as soon as it is saved: that of one
    /// connection. What else a runtime has goes to it with a download.
    #[must_use]
    pub fn stores(&self, change: &Change) -> bool {
        matches!(self.owner, SettingsOwner::Connection { .. }) && self.in_use.stores(change)
    }
}

/// What a scope belongs to.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsOwner {
    /// The project: its libraries, its build, its runtimes and its registry.
    Project,
    /// A runtime: all of its settings.
    Runtime,
    /// A chip: the settings that it keeps itself (specification 34 TARGET-02). No file of the project
    /// holds them.
    Chip {
        /// The control endpoint of its runtime.
        endpoint: String,
        /// What it is, such as `ESP32-C6`.
        model: String,
        /// The name of that runtime.
        runtime: String,
    },
    /// One connection of a runtime: its own table and nothing else.
    Connection {
        /// Its protocol.
        protocol: String,
        /// The file that holds the table.
        file: &'static str,
        /// The table's path in that file.
        table: Vec<String>,
    },
}

/// The settings of `item`, or of the open project when no item is named.
///
/// # Errors
///
/// No project is open, the panel does not show the item any more, or the item's project is not on
/// this computer.
pub(crate) fn scope(session: &Session, item: Option<&str>) -> Result<SettingsScope, String> {
    let Some(item) = item else {
        let folder = session.project_folder().ok_or(texts::NO_PROJECT)?;
        return Ok(SettingsScope {
            owner: SettingsOwner::Project,
            title: texts::PROJECT.to_owned(),
            folder: folder.to_owned(),
            catalog: None,
            simulator: false,
            in_use: InUse::Always(texts::PROJECT_EFFECT.to_owned(), None),
        });
    };
    if let Some(runtime) = session.runtime(item) {
        // A chip whose project is elsewhere still tells its own settings.
        return match session.chip_of(item) {
            Some(chip) if runtime.folder.is_none() => Ok(of_chip(session, chip)),
            _ => of(runtime, runtime.name.clone(), SettingsOwner::Runtime),
        };
    }
    if let Some(chip) = session.chip(item) {
        return Ok(of_chip(session, chip));
    }
    let (runtime, connection) = session
        .runtimes()
        .iter()
        .find_map(|runtime| Some((runtime, runtime.connection(item)?)))
        .ok_or(texts::NOT_SHOWN)?;
    let (file, table) = place(connection).ok_or(texts::NO_SETTINGS)?;
    let owner = SettingsOwner::Connection {
        protocol: connection.protocol.clone(),
        file,
        table,
    };
    of(runtime, connection.name.clone(), owner)
}

fn of_chip(session: &Session, chip: &KnownChip) -> SettingsScope {
    let runtime = session.runtime(chip.runtime.as_str());
    SettingsScope {
        owner: SettingsOwner::Chip {
            endpoint: chip.endpoint.clone(),
            model: chip.model.clone(),
            runtime: runtime.map_or_else(|| chip.title.clone(), |runtime| runtime.name.clone()),
        },
        title: chip.title.clone(),
        folder: PathBuf::new(),
        catalog: None,
        simulator: false,
        in_use: InUse::Always(chip_texts::EFFECT.to_owned(), Some(Box::new(restart(chip)))),
    }
}

/// The change that brings one saved connection into the run target that has a copy of the project too.
pub(crate) struct IntoCopy {
    folder: PathBuf,
    endpoint: String,
    protocol: String,
    /// The connection in its file before the save, as the panel showed it.
    instance_id: String,
    shown: Value,
}

impl IntoCopy {
    /// The change of the connection `item`; `None` where no run target has a copy that takes one.
    pub(crate) fn of(session: &Session, item: &str) -> Option<Self> {
        let mut runtimes = session.runtimes().iter();
        let (runtime, connection) =
            runtimes.find_map(|runtime| Some((runtime, runtime.connection(item)?)))?;
        let folder = runtime.folder.clone()?;
        let endpoint = write::copy_of(runtime, &folder)?.to_owned();
        Some(Self {
            folder,
            endpoint,
            protocol: connection.protocol.clone(),
            instance_id: connection.instance_id.clone()?,
            shown: Value::Object(connection.params_known.then(|| connection.params.clone())?),
        })
    }

    /// Stores what the project's files hold now for the connection, which is `saved_as` from now on, and
    /// says whether the run target took it: one that has other settings for it keeps them.
    pub(crate) fn store(&self, saved_as: &str, host: &HostFacts) -> bool {
        let Some(params) = topology::saved_settings(&self.folder, saved_as) else {
            return false;
        };
        let change = json!({
            "protocol": self.protocol,
            "action": "edit",
            "instance_id": self.instance_id,
            "expected_params": self.shown,
            "params": params,
        });
        write::store(host, &self.endpoint, &change)
    }
}

/// Marks the items of `view` whose settings can be edited here, and leads each `Settings` to them.
/// The settings of an item whose project is elsewhere stay in the form that asks its runtime.
pub(crate) fn offer(session: &Session, view: &mut DevicesView) {
    let editable = |item: &ItemId| scope(session, Some(item.as_str())).is_ok();
    for computer in &mut view.computers {
        let Some(chip) = session.chip(computer.id.as_str()) else {
            continue;
        };
        computer.inspector.settings = true;
        // A chip has one card. Its `Settings` are those of the project that it runs; what the chip keeps
        // itself stands beside them, or in their place when the project is elsewhere.
        let card = computer
            .runtimes
            .iter_mut()
            .find(|runtime| runtime.id == chip.runtime && runtime.folder.is_some());
        if let Some(card) = card {
            let own = Action {
                id: "chip_settings".to_owned(),
                label: chip_texts::NETWORK_AND_NAME.to_owned(),
                ..open(&chip.id)
            };
            let more = &mut card.inspector.secondary;
            let last = more.iter().position(|action| action.id == "remove");
            more.insert(last.unwrap_or(more.len()), own.clone());
            card.context_menu.push(own);
        }
    }
    for runtime in view
        .computers
        .iter_mut()
        .flat_map(|computer| &mut computer.runtimes)
    {
        // Without its project, the settings say where they are changed.
        runtime.inspector.settings = true;
        runtime.context_menu.push(open(&runtime.id));
        for connection in &mut runtime.connections {
            if editable(&connection.id) {
                lead(&mut connection.inspector, &connection.id);
            }
        }
    }
}

fn lead(inspector: &mut Inspector, item: &ItemId) {
    inspector.settings = true;
    let fixes = inspector
        .problem
        .iter_mut()
        .flat_map(|problem| &mut problem.fix);
    let mut led = false;
    for action in inspector.primary.iter_mut().chain(fixes) {
        if action.id == OPEN {
            // One that names the setting to correct opens at it.
            if !matches!(
                action.op,
                Op::Ui {
                    ui: UiOp::Settings { .. }
                }
            ) {
                action.op = open(item).op;
            }
            led = true;
        }
    }
    // A protocol without a form has its settings all the same; what the item waits for comes first.
    if !led {
        let first = inspector.primary.first().map(|action| action.emphasis);
        inspector
            .primary
            .insert(usize::from(first == Some(Emphasis::Primary)), open(item));
    }
}

/// What puts the settings of a chip whose program is stopped into use.
fn restart(chip: &KnownChip) -> Action {
    Action {
        id: "restart".to_owned(),
        label: chip_texts::RESTART.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Primary,
        confirm: Some(Confirm {
            text: chip_texts::restart_starts(&chip.model),
            confirm: chip_texts::RESTART.to_owned(),
            cancel: CANCEL.to_owned(),
        }),
        op: Op::Rust {
            action: "chip.restart".to_owned(),
            payload: json!({
                "pane": format!("inspector:{}", chip.id.as_str()),
                "computer": chip.id,
            }),
        },
    }
}

const OPEN: &str = "settings";

fn open(item: &ItemId) -> Action {
    Action {
        id: OPEN.to_owned(),
        label: texts::SETTINGS.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui {
            ui: UiOp::Settings {
                item: item.clone(),
                find: None,
            },
        },
    }
}

fn of(
    runtime: &KnownRuntime,
    title: String,
    owner: SettingsOwner,
) -> Result<SettingsScope, String> {
    let folder = runtime
        .folder
        .clone()
        .ok_or_else(|| texts::project_elsewhere(&runtime.name))?;
    Ok(SettingsScope {
        owner,
        title,
        folder,
        catalog: runtime.catalog.clone(),
        simulator: runtime.simulator,
        in_use: InUse::of(runtime),
    })
}

/// Whether the entries of the client `protocol` are found by their name instead of their place.
#[must_use]
pub fn by_name(protocol: &str) -> bool {
    topology::is_named(protocol)
}

/// The item that the connection `item` is under its new name `name`, for a client whose connections
/// are found by name.
#[must_use]
pub fn renamed(item: &str, name: &str) -> Option<String> {
    topology::renamed(item, name)
}

/// The file and the table that hold a connection's settings. A device is an entry of a list at the
/// position that its runtime numbers it with, or with the name that it reports ([`by_name`]); a
/// service is a section of `runtime.toml`.
fn place(connection: &KnownConnection) -> Option<(&'static str, Vec<String>)> {
    let protocol = connection.protocol.trim().to_ascii_lowercase();
    let entry = |list: &[&str]| {
        let index = connection
            .instance_id
            .as_deref()?
            .split_once(':')?
            .1
            .to_owned();
        if !by_name(&protocol) {
            index.parse::<usize>().ok()?;
        }
        Some(
            list.iter()
                .map(|key| (*key).to_owned())
                .chain([index])
                .collect::<Vec<_>>(),
        )
    };
    Some(match protocol.as_str() {
        "ads" => ("ads.toml", entry(&["connections"])?),
        "opcua_client" => ("opcua_client.toml", entry(&["connections"])?),
        "s7" => ("s7.toml", entry(&["connections"])?),
        "enip" => ("enip.toml", entry(&["connections"])?),
        other if link_protocol(other).is_some() => ("io.toml", entry(&["io", "drivers"])?),
        // A service of the Rust half of the program is code, and a simulated plant has a window of
        // its own.
        "service" | crate::plants::PROTOCOL => return None,
        other => (
            "runtime.toml",
            vec!["runtime".to_owned(), section(other).to_owned()],
        ),
    })
}

/// The section of `runtime.toml` that holds the service `protocol`.
#[must_use]
pub fn section(protocol: &str) -> &str {
    match protocol {
        "runtime_cloud" | "federation" => "cloud",
        "realtime_t0" => "realtime",
        // The socket blocks of the program open these; the project says where they may go.
        "tcp" | "tcp_server" | "udp" => "sockets",
        section => section,
    }
}
