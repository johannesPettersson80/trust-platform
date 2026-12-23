//! The simulated plants of a project (specification 47): tanks, heaters and drives that the program
//! controls without hardware. The project keeps them in `simulation.toml`, which `trust_runtime`
//! alone reads, checks and writes. This module asks it in this process, for what the canvas shows of
//! a plant and for the window in which the user sets one up.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use trust_runtime::control::{
    offline_comm_schema_json, offline_fleet_topology_json, OfflinePlantSession,
};

use crate::engine::ReplyError;
use crate::request::{HostFacts, IoValue};
use crate::session::{KnownRuntime, Session};
use crate::texts::{plants as texts, spoken};
use crate::topology;
use crate::view::types::{Action, Emphasis, ItemId, Op, Pane, UiOp};

const CONTRACT: &str = "trust.plant";
const SCHEMA_VERSION: u64 = 1;
/// The file that holds the plants of a project.
pub(crate) const FILE: &str = "simulation.toml";
/// The protocol by which the panel tells a plant from a device.
pub(crate) const PROTOCOL: &str = "plant";
/// The setup window, by which a result is addressed to it.
pub(crate) const PANE: &str = "plant";

/// Opens the setup window for a new plant at `runtime`.
pub(crate) fn new_plant(runtime: &ItemId) -> Op {
    Op::Ui {
        ui: UiOp::Open {
            pane: Pane::Plant {
                runtime: runtime.clone(),
                plant: None,
            },
        },
    }
}

/// The plants of one project, as its files or the runtime that runs it say.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProjectPlants {
    /// The identity by which its runtime and Control Studio know the project.
    pub project_id: String,
    /// Its plants, in the order of the file.
    pub plants: Vec<Plant>,
}

/// One plant.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plant {
    /// Its identity in the project.
    pub id: String,
    /// Its name.
    pub display_name: String,
    /// Its model, such as `gravity_tank`.
    pub model: String,
    /// Whether it runs with the program.
    pub enabled: bool,
    /// The addresses that it takes its commands from.
    pub command_sources: Vec<String>,
    /// The addresses that it writes its measurements to.
    pub feedback_targets: Vec<String>,
    /// The state of the file that holds it.
    #[serde(default)]
    pub saved_configuration_revision: Option<String>,
    /// The state of the file that the runtime started with.
    #[serde(default)]
    pub active_configuration_revision: Option<String>,
    /// Its settings as its window opens them; absent when the window cannot show them.
    #[serde(default)]
    pub configuration: Option<Map<String, Value>>,
    /// What it takes and gives now.
    #[serde(default)]
    pub live_sample: Option<Sample>,
    /// How it is, what matters most first (specification 47 §5.2).
    pub states: Vec<String>,
}

/// What a running plant takes and gives.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Sample {
    /// Its commands, in the order of their addresses.
    pub command: Vec<f64>,
    /// Its measurements, in the order of their addresses.
    pub feedback: Vec<f64>,
}

/// Why a request about plants was refused.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refused {
    /// The stable code, such as `revision_conflict`.
    pub(crate) code: String,
    /// The reason in words.
    pub(crate) message: String,
    /// What the refusal says beside them.
    pub(crate) result: Value,
}

/// Asks about the plants of the project in `folder`.
///
/// # Errors
///
/// The project's file cannot be read or written, or the request is refused.
pub(crate) fn ask(folder: &Path, operation: &str, mut params: Value) -> Result<Value, Refused> {
    params["contract"] = json!(CONTRACT);
    params["schema_version"] = json!(SCHEMA_VERSION);
    let request = json!({ "id": 1, "type": operation, "params": params });
    let mut answer = OfflinePlantSession::new(folder.to_owned()).request_json(request);
    let result = answer["result"].take();
    if answer["ok"] == true {
        return Ok(result);
    }
    let text = |key: &str| answer[key].as_str().unwrap_or_default().to_owned();
    Err(Refused {
        code: text("error_code"),
        message: text("error"),
        result,
    })
}

/// What a runtime is asked about the plants of the project `project_id`.
pub(crate) fn status_params(project_id: &str) -> Value {
    json!({
        "contract": CONTRACT,
        "schema_version": SCHEMA_VERSION,
        "project_id": project_id,
    })
}

/// The plants of the project in `folder` with what the runtime that runs it said of them, null when
/// it said nothing.
///
/// # Errors
///
/// The project's file cannot be read.
pub(crate) fn read(folder: &Path, status: &Value) -> Result<ProjectPlants, String> {
    let answer = ask(folder, "plant.topology", json!({ "status": status }))
        .map_err(|refused| refused.message)?;
    serde_json::from_value(answer).map_err(|error| error.to_string())
}

/// The plants of the project in `folder` while nothing runs it.
///
/// # Errors
///
/// The project's file cannot be read.
pub(crate) fn read_stopped(folder: &Path) -> Result<ProjectPlants, String> {
    let saved = read(folder, &Value::Null)?;
    if saved.plants.is_empty() {
        return Ok(saved);
    }
    // A stopped project answers that no runtime runs its plants, which is no failure.
    let status = ask(
        folder,
        "plant.status",
        json!({ "project_id": saved.project_id }),
    )
    .unwrap_or_else(|refused| refused.result);
    read(folder, &status)
}

/// The tables of the setup window: the models, their fields, and the choices of each.
pub(crate) fn tables() -> &'static Value {
    static TABLES: OnceLock<Value> = OnceLock::new();
    TABLES.get_or_init(|| {
        ask(Path::new(""), "plant.capabilities", json!({}))
            .map(|mut answer| answer["editor"].take())
            .unwrap_or_default()
    })
}

/// The product name of the model `kind`.
pub(crate) fn model_name(kind: &str) -> String {
    let named = |model: &&Value| model["kind"] == kind;
    tables()["models"]
        .as_array()
        .and_then(|models| models.iter().find(named)?["productName"].as_str())
        .map_or_else(|| kind.replace('_', " "), str::to_owned)
}

/// What the setup window of a plant asks, the argument of `trust-lsp.devicesPlant`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlantRequest {
    /// The panel's session.
    pub session: String,
    /// The runtime whose program the plant belongs to.
    pub runtime: String,
    /// The plant; without it the window sets up a new one.
    #[serde(default)]
    pub plant: Option<String>,
    /// What is asked.
    pub operation: PlantOperation,
    /// For [`PlantOperation::Edit`], the draft as the window holds it.
    #[serde(default)]
    pub draft: Option<Value>,
    /// For [`PlantOperation::Edit`], the change that the user made to it.
    #[serde(default)]
    pub action: Option<Value>,
    /// For [`PlantOperation::Edit`], the signals that the window offers.
    #[serde(default)]
    pub signals: Option<Value>,
    /// The facts that only VS Code knows.
    #[serde(default)]
    pub host: HostFacts,
}

/// What the setup window asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlantOperation {
    /// What the window opens with: the draft, the tables and the signals.
    Open,
    /// The signals of the program, with their values now.
    Signals,
    /// A check of the draft, with a change to it.
    Edit,
}

impl PlantOperation {
    /// Whether the answer names the program's variables, which the language server compiles.
    #[must_use]
    pub fn needs_program(self) -> bool {
        matches!(self, Self::Open | Self::Signals)
    }
}

/// What the setup window opens with.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Opened {
    /// The draft of the plant.
    pub draft: Value,
    /// The models, their fields, and the choices of each.
    pub tables: Value,
    /// The signals of the program.
    pub signals: Value,
    /// Saves the draft over the state that was opened.
    pub save: Action,
}

/// The folder whose plants `request` is about.
///
/// # Errors
///
/// The panel does not show the runtime any more, or its project is not on this computer.
pub(crate) fn folder(session: &Session, runtime: &str) -> Result<PathBuf, String> {
    known(session, runtime)?
        .folder
        .clone()
        .ok_or_else(|| texts::PROJECT_ELSEWHERE.to_owned())
}

fn known<'a>(session: &'a Session, runtime: &str) -> Result<&'a KnownRuntime, String> {
    session
        .runtime(runtime)
        .ok_or_else(|| texts::NOT_SHOWN.to_owned())
}

/// What the plant `plant` of `runtime` is on the canvas.
pub(crate) fn item(runtime: &ItemId, plant: &str) -> ItemId {
    ItemId(topology::encode(&[
        Some(PROTOCOL),
        Some(runtime.as_str()),
        Some(plant),
    ]))
}

/// The plant that the panel shows as `item` on `runtime`: its identity in the project.
pub(crate) fn plant_of(runtime: &KnownRuntime, item: &str) -> Option<String> {
    let connection = runtime.connection(item)?;
    (connection.protocol == PROTOCOL)
        .then(|| connection.params.get("plant")?.as_str().map(str::to_owned))
        .flatten()
}

/// The runtime of a request, as the answer needs it once the panel is free again.
#[derive(Debug, Clone)]
pub(crate) struct Site {
    folder: PathBuf,
    id: String,
    name: String,
    plant: Option<String>,
}

/// Resolves what `request` names from what the panel last showed.
///
/// # Errors
///
/// The panel does not show it any more, or the runtime's project is not on this computer.
pub(crate) fn site(session: &Session, request: &PlantRequest) -> Result<Site, String> {
    let runtime = known(session, &request.runtime)?;
    let plant = match &request.plant {
        Some(item) => Some(plant_of(runtime, item).ok_or(texts::PLANT_NOT_SHOWN)?),
        None => None,
    };
    Ok(Site {
        folder: folder(session, &request.runtime)?,
        id: request.runtime.clone(),
        name: runtime.name.clone(),
        plant,
    })
}

/// Answers `request`; `compiled` holds the variables of the program, for the signals.
///
/// # Errors
///
/// The project cannot be read, or the plant is not in it any more.
pub(crate) fn answer(
    site: &Site,
    request: &PlantRequest,
    compiled: Option<&Value>,
) -> Result<Value, ReplyError> {
    let refused = |refused: Refused| ReplyError::new(&refused.code, refused.message);
    match request.operation {
        PlantOperation::Open => {
            let draft = draft(site)?;
            let opened = Opened {
                save: save_action(request, &draft["savedConfigurationRevision"]),
                draft,
                tables: tables().clone(),
                signals: signals(site, compiled, &request.host.io_state).map_err(refused)?,
            };
            serde_json::to_value(opened)
                .map_err(|error| ReplyError::new("plant_failed", error.to_string()))
        }
        PlantOperation::Signals => signals(site, compiled, &request.host.io_state).map_err(refused),
        PlantOperation::Edit => {
            let mut params = json!({
                "project_id": project_id(&site.folder).map_err(refused)?,
                "draft": request.draft,
            });
            for (key, value) in [("action", &request.action), ("signals", &request.signals)] {
                if let Some(value) = value {
                    params[key] = value.clone();
                }
            }
            ask(&site.folder, "plant.edit", params).map_err(refused)
        }
    }
}

/// What `Save` does in the window that `request` opens: the plant goes over the state `revision`.
fn save_action(request: &PlantRequest, revision: &Value) -> Action {
    let mut payload = json!({ "runtime": request.runtime, "pane": PANE });
    for (key, value) in [
        ("plant", json!(request.plant)),
        ("revision", revision.clone()),
    ] {
        if !value.is_null() {
            payload[key] = value;
        }
    }
    Action {
        id: "save".to_owned(),
        label: texts::SAVE.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Primary,
        confirm: None,
        op: Op::Rust {
            action: "plant.save".to_owned(),
            payload,
        },
    }
}

/// The identity of the project in `folder`.
fn project_id(folder: &Path) -> Result<String, Refused> {
    let mut answer = ask(folder, "plant.capabilities", json!({}))?;
    Ok(text(answer["project_id"].take()))
}

/// The signals that a plant can take and give: the variables of the program that `compiled` holds,
/// with their values now, and the drivers that already use an address.
fn signals(site: &Site, compiled: Option<&Value>, live: &[IoValue]) -> Result<Value, Refused> {
    let values: Vec<Value> = live
        .iter()
        .map(|entry| json!({ "name": entry.name, "address": entry.address, "value": entry.value }))
        .collect();
    let mut params = json!({
        "project_id": project_id(&site.folder)?,
        "compiled": compiled,
        // The catalog looks a value up by its address, whatever kind of address that is.
        "live": { "inputs": values, "outputs": values, "memory": values },
    });
    if let Ok(schema) = offline_comm_schema_json(None) {
        params["communication_schema"] = schema;
    }
    if let Ok(topology) = offline_fleet_topology_json(&site.folder) {
        params["communication_topology"] = topology;
    }
    Ok(ask(&site.folder, "plant.signals", params)?["signals"].take())
}

/// The draft that the setup window starts with: the saved plant, or a new one whose model, values
/// and identity `plant.edit` proposes when the window opens it.
fn draft(site: &Site) -> Result<Value, ReplyError> {
    let Some(id) = &site.plant else {
        return Ok(json!({
            "id": format!("draft:plant:{}", site.id),
            "plantId": "",
            "displayName": "",
            "description": "",
            "runtimeId": site.id,
            "runtimeName": spoken(&site.name),
            "enabled": true,
            "startingPoint": "",
            "model": "",
            "parameters": {},
            "initialState": [],
            "modelValuesTouched": false,
            "commandSources": [],
            "feedbackTargets": [],
            "dirty": true,
            "persisted": false,
        }));
    };
    let saved = read(&site.folder, &Value::Null)
        .map_err(|error| ReplyError::new("project_unreadable", error))?;
    let plant = saved
        .plants
        .iter()
        .find(|plant| plant.id == *id)
        .ok_or_else(|| ReplyError::new("not_shown", texts::PLANT_NOT_SHOWN))?;
    let configuration = plant
        .configuration
        .clone()
        .ok_or_else(|| ReplyError::new("not_editable", texts::NOT_EDITABLE))?;
    let mut draft = Value::Object(configuration);
    for (key, value) in [
        ("id", json!(format!("plant:{}:{id}", site.id))),
        ("projectId", json!(saved.project_id)),
        ("originalPlantId", json!(id)),
        ("plantId", json!(id)),
        ("displayName", json!(plant.display_name)),
        ("runtimeId", json!(site.id)),
        ("runtimeName", json!(spoken(&site.name))),
        ("enabled", json!(plant.enabled)),
        ("startingPoint", json!("")),
        ("model", json!(plant.model)),
        ("modelValuesTouched", json!(false)),
        ("commandSources", json!(plant.command_sources)),
        ("feedbackTargets", json!(plant.feedback_targets)),
        (
            "savedConfigurationRevision",
            json!(plant.saved_configuration_revision),
        ),
        ("dirty", json!(false)),
        ("persisted", json!(true)),
    ] {
        draft[key] = value;
    }
    if draft["description"].is_null() {
        draft["description"] = json!("");
    }
    Ok(draft)
}

/// Saves `plant` into the project in `folder`: over the state `revision` of its file, which the
/// window opened, or over the state now for a new plant.
///
/// # Errors
///
/// The plant is not valid, the file changed since `revision`, or it cannot be written.
pub(crate) fn save(folder: &Path, plant: &Value, revision: Option<&str>) -> Result<(), Refused> {
    change(folder, "plant.save", json!({ "plant": plant }), revision).map(|_| ())
}

/// Takes the plant `id` out of the project in `folder`.
///
/// # Errors
///
/// The file changed since `revision`, or it cannot be written.
pub(crate) fn remove(folder: &Path, id: &str, revision: Option<&str>) -> Result<(), Refused> {
    change(folder, "plant.remove", json!({ "plant_id": id }), revision).map(|_| ())
}

fn change(
    folder: &Path,
    operation: &str,
    mut params: Value,
    revision: Option<&str>,
) -> Result<Value, Refused> {
    let mut now = ask(folder, "plant.read", json!({}))?;
    params["project_id"] = now["project_id"].take();
    params["expected_revision"] = revision.map_or_else(
        || now["configuration_revision"].take(),
        |known| json!(known),
    );
    params["operation_id"] = json!(operation_id());
    ask(folder, operation, params)
}

/// A name for one change, which no other change has.
fn operation_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    format!("devices-{}-{now}", std::process::id())
}

fn text(value: Value) -> String {
    match value {
        Value::String(text) => text,
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests;
