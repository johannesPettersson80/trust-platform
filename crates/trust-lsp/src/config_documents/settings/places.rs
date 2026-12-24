//! Which settings stand together (specification 25 §5.9). A file is ordered for its reader; the user
//! looks for what a runtime does. The list names tables, never keys: a key that a reader gains
//! shows in its table by itself, and a table that no section names shows under `Other settings`.

use serde::Serialize;
use trust_devices::panes::forms::{Catalog, CatalogProtocol};
use trust_devices::settings::{self, SettingsOwner, SettingsScope};
use trust_runtime::bundle_builder::io_variables::{file_devices, names_in_the_program};

use super::documents::Document;
use super::tree::{self, Node, Subject};

/// Settings that stand together under one title.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Section {
    /// Its identity in the item.
    pub(super) id: String,
    /// The heading that it stands under in the list of an item with many sections.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub(super) group: &'static str,
    /// Its title; empty for the only section of an item.
    pub(super) title: String,
    /// What it is about.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub(super) help: &'static str,
    /// What it holds now, in a few words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) summary: Option<String>,
    /// The file of its settings, which a change names.
    pub(super) document: &'static str,
    pub(super) nodes: Vec<Node>,
}

struct Place {
    group: &'static str,
    title: &'static str,
    help: &'static str,
    document: &'static str,
    tables: &'static [&'static str],
}

const PROGRAM: &str = "Program";
const ACCESS: &str = "Access";
const SERVERS: &str = "What others can read here";
const CLIENTS: &str = "Connections to other systems";
const DIAGNOSTICS: &str = "Diagnostics";
const SIMULATION: &str = "Simulation";
const PROJECT: &str = "Project";
const EQUIPMENT: &str = "Plant and display";

const fn place(
    group: &'static str,
    title: &'static str,
    help: &'static str,
    document: &'static str,
    tables: &'static [&'static str],
) -> Place {
    Place {
        group,
        title,
        help,
        document,
        tables,
    }
}

pub(super) const RUNTIME: &str = "runtime.toml";
/// The one table of a section that holds everything of its file.
const WHOLE_FILE: &[&str] = &[""];

/// The sections of a runtime, in the order that a user meets them.
const RUNTIME_PLACES: [Place; 28] = [
    place(
        PROGRAM,
        "Program and cycle",
        "How often the program runs, and its tasks.",
        RUNTIME,
        &["resource", "runtime.execution_backend", "bundle"],
    ),
    place(
        PROGRAM,
        "Retained values",
        "The values that survive a restart and a power cut.",
        RUNTIME,
        &["runtime.retain"],
    ),
    place(
        PROGRAM,
        "Watchdog and faults",
        "What happens when a cycle takes too long or the program fails.",
        RUNTIME,
        &["runtime.watchdog", "runtime.fault"],
    ),
    place(
        PROGRAM,
        "Safe outputs",
        "The values that the outputs take when the program stops or fails.",
        "io.toml",
        &["io.safe_state"],
    ),
    place(
        PROGRAM,
        "Real time",
        "What the computer must give so that every cycle is on time.",
        RUNTIME,
        &["runtime.realtime"],
    ),
    place(
        ACCESS,
        "Control access",
        "Who may start, stop, download and debug, and with which token.",
        RUNTIME,
        &["runtime.control"],
    ),
    place(
        ACCESS,
        "Encryption",
        "The certificate that protects the connections to this runtime.",
        RUNTIME,
        &["runtime.tls"],
    ),
    place(
        ACCESS,
        "Signed downloads",
        "Whether the runtime takes only programs that a known key signed.",
        RUNTIME,
        &["runtime.deploy"],
    ),
    place(
        ACCESS,
        "Discovery",
        "How other computers find this runtime.",
        RUNTIME,
        &["runtime.discovery"],
    ),
    place(
        SERVERS,
        "Web and HMI",
        "The operator display and the pages that a browser opens.",
        RUNTIME,
        &["runtime.web"],
    ),
    place(
        SERVERS,
        "OPC UA server",
        "Variables for SCADA systems, displays and historians.",
        RUNTIME,
        &["runtime.opcua"],
    ),
    place(
        SERVERS,
        "ADS server",
        "Variables for TwinCAT and other ADS programs.",
        RUNTIME,
        &["runtime.ads_server"],
    ),
    place(
        SERVERS,
        "OpenOT",
        "Evidence for an OpenOT collector on this computer.",
        RUNTIME,
        &["runtime.openot"],
    ),
    place(
        CLIENTS,
        "Beckhoff TwinCAT",
        "Reads and writes variables of TwinCAT PLCs.",
        RUNTIME,
        &["runtime.ads"],
    ),
    place(
        CLIENTS,
        "OPC UA servers",
        "Reads and writes variables of machines that offer them over OPC UA.",
        RUNTIME,
        &["runtime.opcua_client"],
    ),
    place(
        CLIENTS,
        "Siemens S7",
        "Reads and writes data of S7 PLCs.",
        RUNTIME,
        &["runtime.s7"],
    ),
    place(
        CLIENTS,
        "Rockwell Logix",
        "Reads and writes variables of Logix controllers.",
        RUNTIME,
        &["runtime.enip"],
    ),
    place(
        CLIENTS,
        "Sockets",
        "Where the program's own TCP and UDP blocks may connect.",
        RUNTIME,
        &["runtime.sockets"],
    ),
    place(
        CLIENTS,
        "Other truST runtimes",
        "Shares variables with them.",
        RUNTIME,
        &["runtime.mesh"],
    ),
    place(
        CLIENTS,
        "Runtimes at other sites",
        "What they may read and change here.",
        RUNTIME,
        &["runtime.cloud"],
    ),
    place(
        DIAGNOSTICS,
        "Log and events",
        "What the runtime writes down, and how much it keeps.",
        RUNTIME,
        &["runtime.log", "runtime.events", "runtime.trace"],
    ),
    place(
        DIAGNOSTICS,
        "History and alerts",
        "Recorded variables, limits that raise an alert, and Prometheus.",
        RUNTIME,
        &["runtime.observability"],
    ),
    place(
        DIAGNOSTICS,
        "Identify",
        "The output that blinks to show which box this is.",
        RUNTIME,
        &["runtime.identify"],
    ),
    place(
        SIMULATION,
        "Speed and time",
        "How fast simulated time passes.",
        "simulation.toml",
        &["simulation"],
    ),
    place(
        SIMULATION,
        "Simulated plants",
        "Plants that answer the program's outputs.",
        "simulation.toml",
        &["plants", "plant_events"],
    ),
    place(
        SIMULATION,
        "Couplings",
        "Outputs that switch inputs, as wires and limit switches do.",
        "simulation.toml",
        &["couplings"],
    ),
    place(
        SIMULATION,
        "Disturbances",
        "Values and faults that arrive at a set time.",
        "simulation.toml",
        &["disturbances"],
    ),
    place(
        SIMULATION,
        "Joints",
        "Robot joints and motors that move in the simulation.",
        "simulation.toml",
        &["physics"],
    ),
];

/// The sections of the project itself.
const PROJECT_PLACES: [Place; 13] = [
    place(
        PROJECT,
        "Sources and libraries",
        "The folders of the program and the libraries that it uses.",
        "trust-lsp.toml",
        &[
            "project",
            "libraries",
            "dependencies",
            "package",
            "native",
            "dependency_policy",
            "signing",
        ],
    ),
    place(
        PROJECT,
        "Build",
        "How the program is compiled.",
        "trust-lsp.toml",
        &["build", "targets"],
    ),
    place(
        PROJECT,
        "Warnings",
        "What the editor warns about.",
        "trust-lsp.toml",
        &["diagnostics"],
    ),
    place(
        PROJECT,
        "Editor",
        "How the editor reads a large project.",
        "trust-lsp.toml",
        &["indexing", "workspace", "telemetry", "runtime"],
    ),
    place(
        PROJECT,
        "Rust program",
        "The Rust half of the program and its services.",
        "trust.toml",
        &[
            "rust", "timing", "services", "resource", "tasks", "programs", "globals", "bindings",
        ],
    ),
    place(
        "Runtimes and devices",
        "Runtimes on this computer",
        "Those that truST starts and stops here. The canvas adds and removes them for you.",
        "fleet.toml",
        &["runtime"],
    ),
    place(
        "Runtimes and devices",
        "Computers",
        "Those that you put on the canvas beside this one. The canvas adds and removes them for you.",
        ".trust-runtime/devices.toml",
        &["computers"],
    ),
    place(
        "Runtimes and devices",
        "Runtimes with this project",
        "Those elsewhere that got its program, or a device, from here. The canvas adds them for you.",
        ".trust-runtime/devices.toml",
        &["runtimes"],
    ),
    place(
        "Runtimes and devices",
        "Device search",
        "What the search looks for, and the devices that it hides.",
        ".trust-runtime/devices.toml",
        &["discover"],
    ),
    place(
        EQUIPMENT,
        "Equipment",
        "The equipment of the plant and the variables that drive it.",
        "plant.toml",
        &["equipment"],
    ),
    place(
        EQUIPMENT,
        "Operator display",
        "The size, the colours and the first page of the display.",
        "hmi/screen.toml",
        WHOLE_FILE,
    ),
    place(
        "Delivery",
        "Deployment keys",
        "The public keys whose programs a runtime accepts.",
        "security/deploy-keys.toml",
        &["keys"],
    ),
    place(
        "Delivery",
        "Package registry",
        "Who may read and publish packages.",
        "registry.toml",
        &["registry"],
    ),
];

/// The sections of a chip's own settings.
const CHIP_PLACES: [Place; 8] = [
    chip(
        "Name",
        "What the chip is called in its network.",
        &["device"],
    ),
    chip(
        "Wi-Fi",
        "The wireless network that the chip joins.",
        &["network.wifi"],
    ),
    chip(
        "Ethernet",
        "The address of the chip's network cable.",
        &["network.ethernet"],
    ),
    chip(
        "Control access",
        "The token that every connection to the chip needs. Without one, only the USB cable \
         reaches it.",
        &["control"],
    ),
    chip(
        "Bluetooth",
        "Whether the chip can be found over Bluetooth.",
        &["bluetooth"],
    ),
    chip("Time", "Where the chip gets the time from.", &["time"]),
    chip(
        "Signed downloads",
        "The keys whose programs the chip accepts.",
        &["signing"],
    ),
    chip(
        "Board",
        "What the chip cannot measure on its board.",
        &["hardware"],
    ),
];

const fn chip(title: &'static str, help: &'static str, tables: &'static [&'static str]) -> Place {
    place("", title, help, super::chip::DOCUMENT, tables)
}

/// The files that an item's settings are in.
pub(super) fn documents(scope: &SettingsScope) -> Vec<&'static str> {
    match &scope.owner {
        SettingsOwner::Connection { file, .. } => vec![*file],
        SettingsOwner::Chip { .. } => Vec::new(),
        SettingsOwner::Runtime => {
            let mut files = vec!["runtime.toml", "io.toml"];
            // A copy of the project on another device has nothing of what simulates here.
            let simulates = !scope.in_use.has_a_copy();
            if simulates && (scope.simulator || scope.folder.join("simulation.toml").exists()) {
                files.push("simulation.toml");
            }
            files
        }
        SettingsOwner::Project => {
            let mut files: Vec<&'static str> = Vec::new();
            for place in &PROJECT_PLACES {
                if !files.contains(&place.document) {
                    files.push(place.document);
                }
            }
            files
        }
    }
}

/// The settings of an item, from the files that hold them.
pub(super) fn sections(scope: &SettingsScope, documents: &[Document]) -> Vec<Section> {
    match &scope.owner {
        SettingsOwner::Connection {
            table, protocol, ..
        } => documents
            .iter()
            .map(|document| {
                let table = own_table(document, protocol, table);
                // A service of the runtime is a section of its file, and its words are there.
                let service = document.name == RUNTIME;
                let called = called_in_the_program(scope, document, protocol, &table);
                let subject = Subject {
                    of: if service { RUNTIME } else { protocol },
                    skip: if service { 0 } else { table.len() },
                    form: super::own_form(scope),
                    called: &called,
                };
                let mut nodes = tree::below(&document.rows(), &table, subject);
                // The table of a single driver also holds what belongs to every driver.
                nodes.retain(|node| {
                    !node.key.starts_with("io.safe_state") && node.key != "io.drivers"
                });
                tree::keep_in_sight(&mut nodes);
                Section {
                    id: protocol.clone(),
                    group: "",
                    title: String::new(),
                    help: "",
                    summary: None,
                    document: document.name,
                    nodes,
                }
            })
            .collect(),
        SettingsOwner::Runtime => placed(&RUNTIME_PLACES, documents, scope.catalog.as_ref()),
        SettingsOwner::Chip { .. } => placed(&CHIP_PLACES, documents, None),
        SettingsOwner::Project => placed(&PROJECT_PLACES, documents, None),
    }
}

/// What the program calls the values of the Modbus device at `table` of `document` that have no name in the file.
fn called_in_the_program(
    scope: &SettingsScope,
    document: &Document,
    protocol: &str,
    table: &[String],
) -> Vec<(&'static str, usize, String)> {
    if protocol != "modbus_tcp" {
        return Vec::new();
    }
    let index = table.last().and_then(|key| key.parse().ok()).unwrap_or(0);
    let device = file_devices(document.text()).into_iter().nth(index);
    device.map_or_else(Vec::new, |device| {
        names_in_the_program(&scope.folder, &device.params)
    })
}

/// The table of a connection in `document`. A project with one driver may write it without a list,
/// and a PLC is found by its name.
fn own_table(document: &Document, protocol: &str, table: &[String]) -> Vec<String> {
    let single = document.name == "io.toml" && document.values["io"]["drivers"].is_null();
    if single {
        return vec!["io".to_owned()];
    }
    let mut table = table.to_vec();
    if let Some(place) = named_place(document, protocol, &table)
        && let Some(entry) = table.last_mut()
    {
        *entry = place.to_string();
    }
    table
}

/// Where the entry that `table` names stands in its list, for a client whose entries have names.
fn named_place(document: &Document, protocol: &str, table: &[String]) -> Option<usize> {
    let [list, entry] = table else {
        return None;
    };
    document.values[list.as_str()]
        .as_array()
        .filter(|_| settings::by_name(protocol))?
        .iter()
        .position(|own| own["name"] == entry.as_str())
}

/// Where the entry of `scope` stands in its file, for a PLC, which is found by its name.
pub(super) fn place_by_name(scope: &SettingsScope, documents: &[Document]) -> Option<usize> {
    let SettingsOwner::Connection {
        protocol,
        file,
        table,
    } = &scope.owner
    else {
        return None;
    };
    let document = documents.iter().find(|own| own.name == *file)?;
    named_place(document, protocol, table)
}

/// `scope` and its item once the entry at `place` was saved in `documents` under another name.
/// `None` when the name stayed.
pub(super) fn renamed(
    scope: &SettingsScope,
    item: &str,
    place: usize,
    documents: &[Document],
) -> Option<(SettingsScope, String)> {
    let SettingsOwner::Connection { file, table, .. } = &scope.owner else {
        return None;
    };
    let document = documents.iter().find(|own| own.name == *file)?;
    let list = table.first()?;
    let name = document.values[list.as_str()][place]["name"].as_str()?;
    if table.last().map(String::as_str) == Some(name) {
        return None;
    }
    let item = settings::renamed(item, name)?;
    let mut scope = scope.clone();
    name.clone_into(&mut scope.title);
    if let SettingsOwner::Connection { table, .. } = &mut scope.owner {
        *table = vec![list.clone(), name.to_owned()];
    }
    Some((scope, item))
}

/// The form that writes `table` of `runtime.toml`, whose words its section uses too.
fn form<'a>(catalog: Option<&'a Catalog>, table: &str) -> Option<&'a CatalogProtocol> {
    let section = table.strip_prefix("runtime.")?;
    catalog?
        .protocols
        .iter()
        .find(|protocol| settings::section(&protocol.id) == section)
}

fn placed(places: &[Place], documents: &[Document], catalog: Option<&Catalog>) -> Vec<Section> {
    let mut sections = Vec::new();
    let mut others = Vec::new();
    for document in documents {
        let rows = document.rows();
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|row| !is_elsewhere(document.name, &row.key))
            .collect();
        let path = |table: &str| {
            table
                .split('.')
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let mut placed = Vec::new();
        let of_file = Subject {
            of: document.name,
            skip: 0,
            form: None,
            called: &[],
        };
        for (index, place) in places.iter().enumerate() {
            if place.document != document.name {
                continue;
            }
            let mut nodes = Vec::new();
            for name in place.tables {
                let table = path(name);
                let subject = Subject {
                    form: form(catalog, name),
                    ..of_file
                };
                nodes.extend(tree::below(&rows, &table, subject));
                placed.push(table);
            }
            if nodes.is_empty() {
                continue;
            }
            tree::keep_in_sight(&mut nodes);
            sections.push((
                index,
                Section {
                    id: format!("{}:{}", document.name, place.tables[0]),
                    group: place.group,
                    title: place.title.to_owned(),
                    help: place.help,
                    summary: tree::summary(&nodes),
                    document: document.name,
                    nodes,
                },
            ));
        }
        // What no section names is shown all the same, so that a new table of a reader is never
        // out of reach.
        let left: Vec<_> = rows
            .into_iter()
            .filter(|row| !placed.iter().any(|table| row.path.starts_with(table)))
            .collect();
        if !left.is_empty() {
            let mut nodes = tree::below(&left, &[], of_file);
            tree::keep_in_sight(&mut nodes);
            others.push(Section {
                id: format!("{}:other", document.name),
                group: "Other settings",
                title: document.name.to_owned(),
                help: "",
                summary: None,
                document: document.name,
                nodes,
            });
        }
    }
    sections.sort_by_key(|(index, _)| *index);
    sections
        .into_iter()
        .map(|(_, section)| section)
        .chain(others)
        .collect()
}

/// A driver has a card of its own on the canvas, which shows its settings. The version of a file's
/// format is the reader's, not the user's.
fn is_elsewhere(document: &str, key: &str) -> bool {
    match document {
        "io.toml" => ["io.drivers", "io.driver", "io.params"]
            .iter()
            .any(|table| key == *table || key.starts_with(&format!("{table}."))),
        "plant.toml" | "hmi/screen.toml" => key == "format",
        _ => false,
    }
}
